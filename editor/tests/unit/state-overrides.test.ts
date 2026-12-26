import { describe, expect, it } from "vitest";
import type { EditTarget } from "../../src/edit-target";
import { CHANGED_BY_ANOTHER } from "../../src/refusal";
import { dropField, noteRefusal, refusedState, resetFieldOf, stateStatus } from "../../src/state-overrides";
import type { View } from "../../src/ops";

type Raw = Record<string, any>;

const file: Raw = {
  id: "login",
  root: {
    id: "root",
    type: "frame",
    children: [
      { id: "title", type: "text", opacity: 0.5 },
      {
        id: "card",
        type: "frame",
        layout: { padding: [8, 8, 8, 8] },
        radius: 4,
        effects: [{ type: "drop-shadow", blur: 4 }],
        fill: { type: "linear", angle: 90, stops: [{ at: 0, color: "#FF0000" }, { at: 1, color: "#0000FF" }] },
      },
    ],
  },
  states: {
    loading: {
      overrides: [
        { target: "title", set: { opacity: 0.5, "style.fontSize": 20, fill: null } },
        {
          target: "card",
          set: {
            "layout.padding": [8, 8, 3, 8],
            radius: [4, 4, 4, 4],
            effects: [{ type: "drop-shadow", blur: 4 }, { type: "drop-shadow", blur: 9 }],
            fill: { type: "radial", stops: [{ at: 0, color: "#FF0000" }, { at: 1, color: "#00FF00" }] },
          },
        },
      ],
    },
    quiet: { overrides: [] },
  },
};

const find = (node: Raw, id: string): Raw | null => {
  if (node.id === id) return node;
  for (const child of node.children ?? []) {
    const found = find(child, id);
    if (found) return found;
  }
  return null;
};

const view: View = { file: (path) => (path === "screens/login.json" ? file : null), node: (_screen, id) => find(file.root, id) };
const at = (node: string, state: string | null): EditTarget => ({ screen: "login", node, state });

describe("stateStatus", () => {
  it("is null outside a state and for a component target", () => {
    expect(stateStatus(view, at("title", null), "opacity")).toBeNull();
    expect(stateStatus(view, { ...at("title", "loading"), component: "button" }, "opacity")).toBeNull();
  });

  it("counts a field set to the same value as the base as overridden and resettable", () => {
    expect(stateStatus(view, at("title", "loading"), "opacity")).toEqual({ overridden: true, resettable: true });
  });

  it("counts a field set to null and a field under or above an overridden key", () => {
    expect(stateStatus(view, at("title", "loading"), "fill")).toEqual({ overridden: true, resettable: true });
    expect(stateStatus(view, at("title", "loading"), "style")).toEqual({ overridden: true, resettable: true });
  });

  it("counts a part of a whole value only where it differs from the base", () => {
    expect(stateStatus(view, at("card", "loading"), "layout.padding.2")).toEqual({ overridden: true, resettable: true });
    expect(stateStatus(view, at("card", "loading"), "layout.padding.0")).toEqual({ overridden: false, resettable: false });
    expect(stateStatus(view, at("card", "loading"), "radius.1")).toEqual({ overridden: false, resettable: false });
    expect(stateStatus(view, at("card", "loading"), "effects.0.blur")).toEqual({ overridden: false, resettable: false });
    expect(stateStatus(view, at("card", "loading"), "fill.stops.1.color")).toEqual({ overridden: true, resettable: true });
    expect(stateStatus(view, at("card", "loading"), "fill.stops.0.color")).toEqual({ overridden: false, resettable: false });
  });

  it("marks a part the base does not have as overridden but not resettable on its own", () => {
    expect(stateStatus(view, at("card", "loading"), "effects.1.blur")).toEqual({ overridden: true, resettable: false });
  });

  it("says not overridden for what the state only inherits, and for a node or state that is gone", () => {
    expect(stateStatus(view, at("title", "loading"), "text")).toEqual({ overridden: false, resettable: false });
    expect(stateStatus(view, at("title", "quiet"), "opacity")).toEqual({ overridden: false, resettable: false });
    expect(stateStatus(view, at("ghost", "loading"), "opacity")).toEqual({ overridden: false, resettable: false });
    expect(stateStatus(view, at("title", "gone"), "opacity")).toEqual({ overridden: false, resettable: false });
  });
});

describe("dropField over a scalar base", () => {
  const base = { id: "root", layout: { padding: 8 }, radius: 4 };

  it("drops a list that equals the scalar on every side once the last dotted override is reset", () => {
    const list = [
      { target: "root", set: { "layout.padding": [8, 8, 20, 8] } },
      { target: "root", set: { "layout.padding.2": 30 } },
    ];
    const result = dropField(list, "root", "layout.padding.2", base);
    expect(result.next).toEqual([]);
    expect(result.dropped).toBe(true);
  });

  it("drops a radius list that equals the scalar on every corner once the last dotted override is reset", () => {
    const list = [
      { target: "root", set: { radius: [4, 9, 4, 4] } },
      { target: "root", set: { "radius.1": 12 } },
    ];
    expect(dropField(list, "root", "radius.1", base).next).toEqual([]);
  });

  it("drops a list that already equals the scalar when the dotted override reset was the last one over it", () => {
    const list = [
      { target: "root", set: { "layout.padding": [8, 8, 8, 8], opacity: 0.5 } },
      { target: "root", set: { "layout.padding.0": 3 } },
    ];
    expect(dropField(list, "root", "layout.padding.0", base).next).toEqual([{ target: "root", set: { opacity: 0.5 } }]);
  });

  it("keeps the list while another dotted override still reaches into it", () => {
    const list = [
      { target: "root", set: { "layout.padding": [8, 8, 20, 8] } },
      { target: "root", set: { "layout.padding.2": 30, "layout.padding.0": 3 } },
    ];
    const result = dropField(list, "root", "layout.padding.2", base);
    expect(result.next).toEqual([
      { target: "root", set: { "layout.padding": [8, 8, 8, 8] } },
      { target: "root", set: { "layout.padding.0": 3 } },
    ]);
  });
});

describe("dropField with more than one entry writing the same value", () => {
  const scalar = { id: "root", layout: { padding: 8 }, radius: 4 };
  const listed = { id: "root", layout: { padding: [8, 8, 8, 8] } };
  const whole = (value: unknown) => ({ target: "root", set: { "layout.padding": value } });

  it("keeps a later entry equal to the base that hides an earlier one, so the other sides stay", () => {
    const result = dropField([whole([20, 20, 20, 20]), whole([8, 8, 8, 8])], "root", "layout.padding.0", scalar);
    expect(result.next).toEqual([whole([8, 20, 20, 20]), whole([8, 8, 8, 8])]);
  });

  it("keeps a later entry that becomes equal to the base while it hides an earlier one", () => {
    const result = dropField([whole([20, 20, 20, 20]), whole([3, 8, 8, 8])], "root", "layout.padding.0", scalar);
    expect(result.next).toEqual([whole([8, 20, 20, 20]), whole([8, 8, 8, 8])]);
  });

  it("does the same for radius corners", () => {
    const list = [
      { target: "root", set: { radius: [9, 9, 9, 9] } },
      { target: "root", set: { radius: [4, 4, 4, 4] } },
    ];
    expect(dropField(list, "root", "radius.2", scalar).next).toEqual([
      { target: "root", set: { radius: [9, 9, 4, 9] } },
      { target: "root", set: { radius: [4, 4, 4, 4] } },
    ]);
  });

  it("keeps a whole value equal to the base that hides an earlier dotted key", () => {
    const list = [{ target: "root", set: { "layout.padding.1": 5 } }, whole([8, 8, 8, 8]), { target: "root", set: { "layout.padding.0": 3 } }];
    expect(dropField(list, "root", "layout.padding.0", listed).next).toEqual([{ target: "root", set: { "layout.padding.1": 5 } }, whole([8, 8, 8, 8])]);
  });

  it("keeps a whole value equal to the base that hides an earlier wider value", () => {
    const wider = { target: "root", set: { layout: { mode: "row", padding: 20 } } };
    const list = [wider, whole([8, 8, 8, 8]), { target: "root", set: { "layout.padding.0": 3 } }];
    expect(dropField(list, "root", "layout.padding.0", scalar).next).toEqual([wider, whole([8, 8, 8, 8])]);
  });

  it("is not stopped by an earlier entry for another node or another field", () => {
    const list = [
      { target: "other", set: { "layout.padding": [20, 20, 20, 20] } },
      { target: "root", set: { opacity: 0.5 } },
      whole([8, 8, 8, 8]),
      { target: "root", set: { "layout.padding.0": 3 } },
    ];
    expect(dropField(list, "root", "layout.padding.0", scalar).next).toEqual([list[0], list[1]]);
  });

  it("keeps a copy after an earlier replace of the node, and drops it after an earlier add under the node", () => {
    const dotted = { target: "root", set: { "layout.padding.0": 3 } };
    const replaced = { op: "replace", target: "root", node: { id: "root", layout: { padding: 20 } } };
    expect(dropField([replaced, whole([8, 8, 8, 8]), dotted], "root", "layout.padding.0", scalar).next).toEqual([replaced, whole([8, 8, 8, 8])]);
    const added = { op: "add", target: "root", node: { id: "extra", type: "text" } };
    expect(dropField([added, whole([8, 8, 8, 8]), dotted], "root", "layout.padding.0", scalar).next).toEqual([added]);
  });

  const spacer = (padding: unknown) => ({ id: "spacer", type: "frame", layout: { padding } });
  const card = (padding: unknown) => ({ id: "card", type: "frame", children: [spacer(padding)] });
  const inner = (value: unknown) => ({ target: "spacer", set: { "layout.padding": value } });
  const dotted = { target: "spacer", set: { "layout.padding.0": 3 } };
  const resetSpacer = (list: Raw[]) => dropField(list, "spacer", "layout.padding.0", spacer(8)).next;

  it("keeps a copy after an earlier replace of an ancestor that holds the node", () => {
    const replaced = { op: "replace", target: "card", node: card(20) };
    expect(resetSpacer([replaced, inner([8, 8, 8, 8]), dotted])).toEqual([replaced, inner([8, 8, 8, 8])]);
  });

  it("keeps a copy after an ancestor that holds the node was removed and added again", () => {
    const removed = { op: "remove", target: "card" };
    const added = { op: "add", target: "root", node: card(20) };
    expect(resetSpacer([removed, added, inner([8, 8, 8, 8]), dotted])).toEqual([removed, added, inner([8, 8, 8, 8])]);
  });

  it("keeps a copy after the node itself was removed and added again", () => {
    const removed = { op: "remove", target: "spacer" };
    const added = { op: "add", target: "card", node: spacer(20) };
    expect(resetSpacer([removed, added, inner([8, 8, 8, 8]), dotted])).toEqual([removed, added, inner([8, 8, 8, 8])]);
  });

  it("keeps a copy after an earlier set of an ancestor's children that hold the node", () => {
    const whole = { target: "card", set: { children: card(20).children } };
    expect(resetSpacer([whole, inner([8, 8, 8, 8]), dotted])).toEqual([whole, inner([8, 8, 8, 8])]);
  });

  it("keeps a copy after an ancestor was replaced under a new id with the node deeper inside", () => {
    const replaced = { op: "replace", target: "card", node: { id: "panel", type: "frame", children: [card(20)] } };
    expect(resetSpacer([replaced, inner([8, 8, 8, 8]), dotted])).toEqual([replaced, inner([8, 8, 8, 8])]);
  });

  it("drops a copy after a replace or add elsewhere that does not hold the node", () => {
    const replaced = { op: "replace", target: "banner", node: { id: "banner", type: "frame", layout: { padding: 20 }, children: [{ id: "note" }] } };
    const added = { op: "add", target: "card", node: { id: "extra", type: "frame", layout: { padding: 20 } } };
    expect(resetSpacer([replaced, added, inner([8, 8, 8, 8]), dotted])).toEqual([replaced, added]);
  });

  it("keeps a whole value equal to the base that hides a wider key of the same entry", () => {
    const both = { target: "root", set: { layout: { mode: "row", padding: 20 }, "layout.padding": [8, 8, 8, 8] } };
    const list = [both, { target: "root", set: { "layout.padding.0": 3 } }];
    expect(dropField(list, "root", "layout.padding.0", scalar).next).toEqual([both]);
  });

  it("drops a wider and a narrower copy of the same entry together", () => {
    const base = { id: "root", layout: { padding: 8 } };
    const both = { target: "root", set: { layout: { padding: 8 }, "layout.padding": [8, 8, 8, 8] } };
    expect(dropField([both, { target: "root", set: { "layout.padding.0": 3 } }], "root", "layout.padding.0", base).next).toEqual([]);
  });

  it("drops every copy when all the entries equal the base", () => {
    const list = [whole([8, 8, 8, 8]), whole([8, 8, 8, 8]), { target: "root", set: { "layout.padding.0": 3 } }];
    expect(dropField(list, "root", "layout.padding.0", scalar).next).toEqual([]);
  });
});

describe("resetFieldOf", () => {
  it("maps the fill type select to the fill", () => {
    expect(resetFieldOf("fill.kind")).toBe("fill");
    expect(resetFieldOf("opacity")).toBe("opacity");
  });
});

describe("noteRefusal", () => {
  it("records the state of a refused edit and ignores everything else", () => {
    refusedState.value = null;
    noteRefusal(at("title", "loading"), { ok: false, conflict: true, currentRev: null, message: CHANGED_BY_ANOTHER });
    expect(refusedState.value).toEqual({ screen: "login", state: "loading" });
    refusedState.value = null;
    noteRefusal(at("title", null), { ok: false, conflict: true, currentRev: null, message: CHANGED_BY_ANOTHER });
    noteRefusal(at("title", "loading"), { ok: false, conflict: true, currentRev: null, message: "other" });
    noteRefusal(at("title", "loading"), { ok: true, projectRev: null, changed: [], fileRevs: {}, entry: null });
    expect(refusedState.value).toBeNull();
  });
});
