import { describe, expect, it } from "vitest";
import {
  actionAvailable,
  changeFillKind,
  editable,
  type EditTarget,
  labelFor,
  nodeFor,
  NOT_AVAILABLE_HERE,
  planNodeAction,
  planOf,
  previewBatch,
  removeChanges,
  resetChanges,
  routeFor,
} from "../../src/edit-target";
import type { PlanOutcome, View } from "../../src/ops";
import { CHANGED_BY_ANOTHER } from "../../src/refusal";
import { refusedState } from "../../src/state-overrides";
import { resolveStateTree, stateRoute } from "../../src/state-target";

type Raw = Record<string, any>;

function screenFile(states: Raw): Raw {
  return {
    schema: "protodactyl/1",
    id: "login",
    root: {
      id: "root",
      type: "frame",
      layout: { mode: "column", gap: 8, padding: [24, 24, 24, 24] },
      children: [
        { id: "title", type: "text", text: "Welcome", fill: "#111111", opacity: 0.5 },
        { id: "card", type: "frame", layout: { mode: "row", gap: 4 }, children: [{ id: "badge", type: "rect", fill: "#00FF00" }] },
      ],
    },
    states,
  };
}

function viewOf(file: Raw | null): View {
  const find = (node: Raw, id: string): Raw | null => {
    if (node.id === id) return node;
    for (const child of node.children ?? []) {
      const found = find(child, id);
      if (found) return found;
    }
    return null;
  };
  return {
    file: (path) => (path === "screens/login.json" ? file : null),
    node: (screen, id) => (screen === "login" && file ? find(file.root, id) : null),
  };
}

function shaped(states: Raw): Raw {
  const file = screenFile(states);
  const card = file.root.children[1];
  card.radius = 4;
  card.effects = [{ type: "drop-shadow", x: 0, y: 2, blur: 4 }];
  card.fill = { type: "linear", angle: 90, stops: [{ at: 0, color: "#FF0000" }, { at: 1, color: "#0000FF" }] };
  return file;
}

const target = (node: string, state = "loading"): EditTarget => ({ screen: "login", node, state });

const outcome = (plan: (view: View) => PlanOutcome, view: View): PlanOutcome => plan(view);

describe("state route", () => {
  it("is registered once imported and makes state targets editable", () => {
    expect(routeFor(target("title"))).toBe(stateRoute);
    expect(editable(target("title"))).toBe(true);
    expect(editable({ screen: "login", node: "title", state: null })).toBe(true);
    expect(routeFor({ screen: "login", node: "title", state: "loading", component: "button" })).toBeNull();
  });

  it("shows the node as the state shows it", () => {
    const file = screenFile({
      loading: {
        overrides: [
          { target: "title", set: { text: "Loading", "layout.gap": 2, opacity: null } },
          { target: "card", set: { "layout.gap": 12 } },
        ],
      },
    });
    const node = nodeFor(viewOf(file), target("title"));
    expect(node).toMatchObject({ id: "title", text: "Loading", fill: "#111111", layout: { gap: 2 } });
    expect(node).not.toHaveProperty("opacity");
    expect(file.root.children[0].text).toBe("Welcome");
    expect(nodeFor(viewOf(file), target("card"))).toMatchObject({ layout: { mode: "row", gap: 12 } });
  });

  it("shows a nested key set under an array index", () => {
    const file = screenFile({ loading: { overrides: [{ target: "root", set: { "layout.padding.2": 40 } }] } });
    expect((nodeFor(viewOf(file), target("root")) as Raw).layout.padding).toEqual([24, 24, 40, 24]);
  });

  it("finds a node the state adds and nothing for one it removes", () => {
    const file = screenFile({
      loading: {
        overrides: [
          { op: "add", target: "card", index: 0, node: { id: "skeleton", type: "rect", fill: "#CCCCCC" } },
          { op: "remove", target: "title" },
        ],
      },
    });
    expect(nodeFor(viewOf(file), target("skeleton"))).toMatchObject({ id: "skeleton", fill: "#CCCCCC" });
    expect(nodeFor(viewOf(file), target("title"))).toBeNull();
    expect(nodeFor(viewOf(file), target("nope"))).toBeNull();
    expect(nodeFor(viewOf(file), target("title", "gone"))).toBeNull();
    expect(nodeFor(viewOf(null), target("title"))).toBeNull();
  });

  it("applies add at an index, replace and remove in order", () => {
    const file = screenFile({
      loading: {
        overrides: [
          { op: "add", target: "root", index: 0, node: { id: "first", type: "rect" } },
          { op: "replace", target: "title", node: { id: "heading", type: "text", text: "New" } },
          { op: "remove", target: "badge" },
        ],
      },
    });
    const tree = resolveStateTree(file, "loading") as Raw;
    expect(tree.children.map((child: Raw) => child.id)).toEqual(["first", "heading", "card"]);
    expect(tree.children[2].children).toEqual([]);
    expect(resolveStateTree(file, "missing")).toBeNull();
  });

  it("writes a set as one state.override with the same dotted keys", () => {
    const view = viewOf(screenFile({ loading: { overrides: [] } }));
    const plan = planOf(target("title"), [{ kind: "set", field: "fill", value: "#FF0000" }]);
    expect(outcome(plan, view)).toEqual({
      batch: [{ op: "state.override", screen: "login", state: "loading", override: { target: "title", set: { fill: "#FF0000" } } }],
      label: "change fill of title in @loading",
    });
  });

  it("writes a nested set with its dotted key", () => {
    const view = viewOf(screenFile({ loading: { overrides: [] } }));
    const plan = planOf(target("root"), [{ kind: "set", field: "layout.padding.2", value: 40 }]);
    expect(outcome(plan, view)).toEqual({
      batch: [{ op: "state.override", screen: "login", state: "loading", override: { target: "root", set: { "layout.padding.2": 40 } } }],
      label: "change padding of root in @loading",
    });
  });

  it("writes several sets of one gesture as one override", () => {
    const view = viewOf(screenFile({ loading: { overrides: [] } }));
    const plan = planOf(target("title"), [
      { kind: "set", field: "text", value: "A" },
      { kind: "set", field: "opacity", value: 0.2 },
    ]);
    const result = outcome(plan, view) as { batch: Raw[] };
    expect(result.batch).toEqual([
      { op: "state.override", screen: "login", state: "loading", override: { target: "title", set: { text: "A", opacity: 0.2 } } },
    ]);
  });

  it("keeps the label within 80 characters with the state suffix", () => {
    const long = "x".repeat(70);
    const view = viewOf(screenFile({ loading: { overrides: [] } }));
    const result = outcome(planOf(target("title"), [{ kind: "set", field: "fill", value: "#000000" }], `change ${long}`), view) as { label: string };
    expect(Array.from(result.label).length).toBeLessThanOrEqual(80);
    expect(result.label.endsWith(" in @loading")).toBe(true);
    expect(labelFor(target("title"), [{ kind: "set", field: "fill", value: 1 }])).toBe("change fill of title");
  });

  it("does not add the suffix twice", () => {
    const view = viewOf(screenFile({ loading: { overrides: [] } }));
    const result = outcome(planOf(target("title"), [{ kind: "set", field: "fill", value: "#000000" }], "change fill in @loading"), view) as { label: string };
    expect(result.label).toBe("change fill in @loading");
  });

  it("edits a node the state added with a set after the add", () => {
    const file = screenFile({
      loading: { overrides: [{ op: "add", target: "card", node: { id: "skeleton", type: "rect", fill: "#CCCCCC" } }] },
    });
    const result = outcome(planOf(target("skeleton"), [{ kind: "set", field: "fill", value: "#999999" }]), viewOf(file));
    expect(result).toEqual({
      batch: [{ op: "state.override", screen: "login", state: "loading", override: { target: "skeleton", set: { fill: "#999999" } } }],
      label: "change fill of skeleton in @loading",
    });
  });

  it("resets by dropping the key from the state's set override", () => {
    const file = screenFile({
      loading: {
        statusBar: "auto",
        overrides: [
          { target: "title", set: { fill: "#FF0000", text: "Loading" } },
          { target: "card", set: { "layout.gap": 9 } },
        ],
      },
    });
    const result = outcome(planOf(target("title"), resetChanges("fill")), viewOf(file));
    expect(result).toEqual({
      batch: [
        {
          op: "state.set",
          screen: "login",
          state: "loading",
          overrides: [
            { target: "title", set: { text: "Loading" } },
            { target: "card", set: { "layout.gap": 9 } },
          ],
        },
      ],
      label: "reset fill of title in @loading",
    });
  });

  it("drops an override whose last key is reset", () => {
    const file = screenFile({ loading: { overrides: [{ target: "title", set: { fill: "#FF0000" } }, { target: "card", set: { "layout.gap": 9 } }] } });
    const result = outcome(planOf(target("title"), [{ kind: "unset", field: "fill" }]), viewOf(file)) as { batch: Raw[] };
    expect(result.batch).toEqual([{ op: "state.set", screen: "login", state: "loading", overrides: [{ target: "card", set: { "layout.gap": 9 } }] }]);
  });

  it("resets keys under a field and keeps the other parts of a whole value the state set", () => {
    const file = screenFile({
      loading: {
        overrides: [
          { target: "root", set: { "layout.padding.0": 1, "layout.padding.1": 2, "layout.gap": 3 } },
          { target: "card", set: { layout: { mode: "column", gap: 7 } } },
        ],
      },
    });
    const first = outcome(planOf(target("root"), [{ kind: "unset", field: "layout.padding" }]), viewOf(file)) as { batch: Raw[] };
    expect(first.batch[0].overrides[0]).toEqual({ target: "root", set: { "layout.gap": 3 } });
    const second = outcome(planOf(target("card"), [{ kind: "unset", field: "layout.gap" }]), viewOf(file)) as { batch: Raw[] };
    expect(second.batch[0].overrides[1]).toEqual({ target: "card", set: { layout: { mode: "column", gap: 4 } } });
  });

  it("resets a set-kind field by dropping the override, not by writing the default", () => {
    const file = screenFile({
      loading: {
        overrides: [
          { target: "card", set: { "fill.angle": 45, "effects.0.blur": 12, "radius.1": 6, "layout.padding.2": 3 } },
          { target: "title", set: { "stroke.width": 4, text: "Hi" } },
        ],
      },
    });
    const view = viewOf(file);
    for (const field of ["fill.angle", "effects.0.blur", "radius.1", "layout.padding.2"]) {
      const result = outcome(planOf(target("card"), resetChanges(field)), view) as { batch: Raw[] };
      expect(result.batch).toHaveLength(1);
      expect(result.batch[0].op).toBe("state.set");
      const kept = result.batch[0].overrides[0];
      expect(Object.keys(kept.set)).not.toContain(field);
      expect(Object.keys(kept.set)).toHaveLength(3);
      expect(JSON.stringify(result.batch)).not.toContain("null");
    }
    const stroke = outcome(planOf(target("title"), resetChanges("stroke.width")), view) as { batch: Raw[] };
    expect(stroke.batch[0].overrides[1]).toEqual({ target: "title", set: { text: "Hi" } });
  });

  it("resets a side inside a whole list by writing the base value there and keeping the other sides", () => {
    const file = screenFile({ loading: { overrides: [{ target: "root", set: { "layout.padding": [1, 2, 3, 4], "layout.gap": 5 } }] } });
    const result = outcome(planOf(target("root"), resetChanges("layout.padding.1")), viewOf(file)) as { batch: Raw[] };
    expect(result.batch).toEqual([
      { op: "state.set", screen: "login", state: "loading", overrides: [{ target: "root", set: { "layout.padding": [1, 24, 3, 4], "layout.gap": 5 } }] },
    ]);
  });

  it("drops the whole list override once every side equals the base", () => {
    const file = screenFile({ loading: { overrides: [{ target: "root", set: { "layout.padding": [24, 2, 24, 24], "layout.gap": 5 } }] } });
    const result = outcome(planOf(target("root"), resetChanges("layout.padding.1")), viewOf(file)) as { batch: Raw[] };
    expect(result.batch[0].overrides).toEqual([{ target: "root", set: { "layout.gap": 5 } }]);
  });

  it("resets a corner of a radius list over a scalar base with the scalar", () => {
    const file = shaped({ loading: { overrides: [{ target: "card", set: { radius: [1, 2, 3, 4] } }] } });
    const result = outcome(planOf(target("card"), resetChanges("radius.2")), viewOf(file)) as { batch: Raw[] };
    expect(result.batch[0].overrides).toEqual([{ target: "card", set: { radius: [1, 2, 4, 4] } }]);
  });

  it("drops a radius list override once every corner equals the scalar base", () => {
    const file = shaped({ loading: { overrides: [{ target: "card", set: { radius: [4, 4, 3, 4] } }] } });
    const result = outcome(planOf(target("card"), resetChanges("radius.2")), viewOf(file)) as { batch: Raw[] };
    expect(result.batch[0].overrides).toEqual([]);
  });

  it("keeps a whole radius list while a later key still reaches inside it over a scalar base", () => {
    const file = shaped({ loading: { overrides: [{ target: "card", set: { radius: [20, 4, 4, 4] } }, { target: "card", set: { "radius.2": 30 } }] } });
    const result = outcome(planOf(target("card"), resetChanges("radius.0")), viewOf(file)) as { batch: Raw[] };
    expect(result.batch[0].overrides).toEqual([{ target: "card", set: { radius: [4, 4, 4, 4] } }, { target: "card", set: { "radius.2": 30 } }]);
  });

  it("resets a part of a whole effects list with the base effect part, and offers nothing for an added effect", () => {
    const file = shaped({
      loading: { overrides: [{ target: "card", set: { effects: [{ type: "drop-shadow", x: 0, y: 2, blur: 12 }, { type: "drop-shadow", x: 1, y: 1, blur: 3 }] } }] },
    });
    const first = outcome(planOf(target("card"), resetChanges("effects.0.blur")), viewOf(file)) as { batch: Raw[] };
    expect(first.batch[0].overrides).toEqual([
      { target: "card", set: { effects: [{ type: "drop-shadow", x: 0, y: 2, blur: 4 }, { type: "drop-shadow", x: 1, y: 1, blur: 3 }] } },
    ]);
    expect(outcome(planOf(target("card"), resetChanges("effects.1.blur")), viewOf(file))).toMatchObject({ batch: [] });
  });

  it("resets a stop of a whole fill the state set, keeping the rest of the fill valid", () => {
    const file = shaped({
      loading: { overrides: [{ target: "card", set: { fill: { type: "radial", stops: [{ at: 0, color: "#00FF00" }, { at: 1, color: "#0000FF" }] } } }] },
    });
    const result = outcome(planOf(target("card"), resetChanges("fill.stops.0.color")), viewOf(file)) as { batch: Raw[] };
    expect(result.batch[0].overrides).toEqual([
      { target: "card", set: { fill: { type: "radial", stops: [{ at: 0, color: "#FF0000" }, { at: 1, color: "#0000FF" }] } } },
    ]);
  });

  it("resets the angle of a whole fill to the base angle and offers nothing for a fill without one", () => {
    const linear = shaped({ loading: { overrides: [{ target: "card", set: { fill: { type: "linear", angle: 45, stops: [{ at: 0, color: "#00FF00" }, { at: 1, color: "#0000FF" }] } } }] } });
    const result = outcome(planOf(target("card"), resetChanges("fill.angle")), viewOf(linear)) as { batch: Raw[] };
    expect(result.batch[0].overrides[0].set.fill.angle).toBe(90);
    const solid = shaped({ loading: { overrides: [{ target: "card", set: { fill: "#FFFFFF" } }] } });
    expect(outcome(planOf(target("card"), resetChanges("fill.angle")), viewOf(solid))).toMatchObject({ batch: [] });
  });

  it("makes fill type None override with no fill whether or not the state overrode the fill", () => {
    const withFill = screenFile({ loading: { overrides: [{ target: "title", set: { fill: "#FF0000" } }] } });
    const result = outcome(planOf(target("title"), changeFillKind("none")), viewOf(withFill));
    expect(result).toMatchObject({
      batch: [{ op: "state.override", screen: "login", state: "loading", override: { target: "title", set: { fill: null } } }],
    });
    const base = outcome(planOf(target("title"), changeFillKind("none")), viewOf(screenFile({ loading: { overrides: [] } })));
    expect(base).toMatchObject({
      batch: [{ op: "state.override", override: { target: "title", set: { fill: null } } }],
    });
  });

  it("does not write a second null when the state already shows no fill", () => {
    const file = screenFile({ loading: { overrides: [{ target: "title", set: { fill: null } }] } });
    expect(outcome(planOf(target("title"), changeFillKind("none")), viewOf(file))).toMatchObject({ batch: [] });
  });

  it("removes a part of the node in a state with a null override, even over an earlier override", () => {
    const file = screenFile({ loading: { overrides: [{ target: "title", set: { opacity: 0.2 } }] } });
    const result = outcome(planOf(target("title"), removeChanges("opacity")), viewOf(file));
    expect(result).toMatchObject({ batch: [{ op: "state.override", override: { target: "title", set: { opacity: null } } }] });
  });

  it("writes nothing when the reset field is already absent in the state", () => {
    const view = viewOf(screenFile({ loading: { overrides: [] } }));
    const result = outcome(planOf(target("title"), [{ kind: "unset", field: "stroke" }]), view);
    expect(result).toEqual({ batch: [], label: "reset stroke of title in @loading" });
  });

  it("sends a reset and a set of one gesture in one batch", () => {
    const file = screenFile({ loading: { overrides: [{ target: "title", set: { fill: "#FF0000" } }] } });
    const result = outcome(
      planOf(target("title"), [
        { kind: "unset", field: "fill" },
        { kind: "set", field: "text", value: "Hi" },
      ]),
      viewOf(file),
    ) as { batch: Raw[] };
    expect(result.batch).toEqual([
      { op: "state.set", screen: "login", state: "loading", overrides: [] },
      { op: "state.override", screen: "login", state: "loading", override: { target: "title", set: { text: "Hi" } } },
    ]);
  });

  it("records which state a refusal was for", () => {
    refusedState.value = null;
    const view = viewOf(screenFile({ loading: { overrides: [] } }));
    stateRoute.plan(view, target("title", "other"), [{ kind: "set", field: "fill", value: "#000000" }], "change fill of title");
    expect(refusedState.value).toEqual({ screen: "login", state: "other" });
  });

  it("refuses when the state, the screen or the node is gone", () => {
    const set = [{ kind: "set" as const, field: "fill", value: "#000000" }];
    const withState = viewOf(screenFile({ loading: { overrides: [] } }));
    expect(outcome(planOf(target("title", "other"), set), withState)).toMatchObject({ refused: CHANGED_BY_ANOTHER });
    expect(outcome(planOf(target("title"), set), viewOf(null))).toMatchObject({ refused: CHANGED_BY_ANOTHER });
    expect(outcome(planOf(target("ghost"), set), withState)).toMatchObject({ refused: CHANGED_BY_ANOTHER });
    const removed = viewOf(screenFile({ loading: { overrides: [{ op: "remove", target: "title" }] } }));
    expect(outcome(planOf(target("title"), set), removed)).toMatchObject({ refused: CHANGED_BY_ANOTHER });
  });

  it("previews the batch a set would write", () => {
    const view = viewOf(screenFile({ loading: { overrides: [] } }));
    expect(previewBatch(view, target("title"), [{ kind: "set", field: "opacity", value: 0.4 }])).toEqual([
      { op: "state.override", screen: "login", state: "loading", override: { target: "title", set: { opacity: 0.4 } } },
    ]);
    expect(previewBatch(viewOf(null), target("title"), [{ kind: "set", field: "opacity", value: 0.4 }])).toEqual([]);
  });
});

describe("state route actions", () => {
  const withState = () => viewOf(screenFile({ loading: { overrides: [] } }));

  it("offers add and remove only", () => {
    expect(actionAvailable(target("title"), "add")).toBe(true);
    expect(actionAvailable(target("title"), "remove")).toBe(true);
    expect(actionAvailable(target("title"), "move")).toBe(false);
    expect(actionAvailable(target("title"), "dup")).toBe(false);
  });

  it("writes an add as an add override with the index", () => {
    const node = { id: "skeleton", type: "rect", size: { w: "fill", h: 120 } };
    const plan = planNodeAction(target("card"), () => ({ kind: "add", parent: "card", index: 0, node }), "add rect skeleton");
    expect(outcome(plan, withState())).toEqual({
      batch: [{ op: "state.override", screen: "login", state: "loading", override: { op: "add", target: "card", index: 0, node } }],
      label: "add rect skeleton in @loading",
    });
  });

  it("leaves the index out when none is given", () => {
    const node = { id: "skeleton", type: "rect" };
    const plan = planNodeAction(target("card"), () => ({ kind: "add", parent: "root", node }), "add rect");
    const result = outcome(plan, withState()) as { batch: Raw[] };
    expect(result.batch[0].override).toEqual({ op: "add", target: "root", node });
  });

  it("writes a remove as a remove override", () => {
    const plan = planNodeAction(target("title"), () => ({ kind: "remove", id: "title" }), "delete title");
    expect(outcome(plan, withState())).toEqual({
      batch: [{ op: "state.override", screen: "login", state: "loading", override: { op: "remove", target: "title" } }],
      label: "delete title in @loading",
    });
  });

  it("removes a node the state added", () => {
    const file = screenFile({ loading: { overrides: [{ op: "add", target: "card", node: { id: "skeleton", type: "rect" } }] } });
    const plan = planNodeAction(target("skeleton"), () => ({ kind: "remove", id: "skeleton" }), "delete skeleton");
    expect(outcome(plan, viewOf(file))).toMatchObject({
      batch: [{ op: "state.override", override: { op: "remove", target: "skeleton" } }],
    });
  });

  it("refuses move and duplicate with the standard message", () => {
    const move = planNodeAction(target("title"), () => ({ kind: "move", id: "title", parent: "card" }), "move title");
    expect(outcome(move, withState())).toEqual({ refused: NOT_AVAILABLE_HERE, label: "move title" });
    const dup = planNodeAction(target("title"), () => ({ kind: "dup", id: "title", newId: "title-2" }), "duplicate title");
    expect(outcome(dup, withState())).toEqual({ refused: NOT_AVAILABLE_HERE, label: "duplicate title" });
  });

  it("refuses an add or remove when the state or the node is gone", () => {
    const add = planNodeAction(target("card", "other"), () => ({ kind: "add", parent: "card", node: { id: "x", type: "rect" } }), "add x");
    expect(outcome(add, withState())).toMatchObject({ refused: CHANGED_BY_ANOTHER });
    const noParent = planNodeAction(target("card"), () => ({ kind: "add", parent: "ghost", node: { id: "x", type: "rect" } }), "add x");
    expect(outcome(noParent, withState())).toMatchObject({ refused: CHANGED_BY_ANOTHER });
    const remove = planNodeAction(target("ghost"), () => ({ kind: "remove", id: "ghost" }), "delete ghost");
    expect(outcome(remove, withState())).toMatchObject({ refused: CHANGED_BY_ANOTHER });
    expect(outcome(remove, viewOf(null))).toMatchObject({ refused: CHANGED_BY_ANOTHER });
  });
});
