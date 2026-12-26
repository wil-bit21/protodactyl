import { describe, expect, it } from "vitest";
import {
  addStroke,
  appendElement,
  changeFillKind,
  clearCompare,
  CHANGED_BY_ANOTHER,
  planOf,
  removeElement,
  replaceElement,
  resetConstraint,
  resetElementKey,
  setConstraint,
  setLinkedSides,
  setSolidColor,
  setElementKey,
  setPositionKey,
  setScrollAxis,
  setSide,
  spliceElement,
  toggleEdge,
  type ChangeSpec,
  type EditTarget,
} from "../../src/edit-target";
import type { View } from "../../src/ops";

const target: EditTarget = { screen: "login", node: "card", state: null };

const viewOf = (node: Record<string, unknown> | null): View => ({ file: () => null, node: () => node });

function plan(spec: ChangeSpec, node: Record<string, unknown> | null) {
  return planOf(target, spec, undefined, "x")(viewOf(node));
}

const setOp = (set: Record<string, unknown>) => ({ op: "node.set", screen: "login", id: "card", set });
const unsetOp = (keys: string[]) => ({ op: "node.unset", screen: "login", id: "card", keys });

describe("a plan on the sender's view", () => {
  it("refuses when the node is gone", () => {
    expect(plan(toggleEdge("top", true), null)).toMatchObject({ refused: CHANGED_BY_ANOTHER });
  });

  it("turns one safe area edge on against the view's list, in model order", () => {
    expect(plan(toggleEdge("bottom", true), { id: "card", safeArea: ["top", "left"] })).toMatchObject({ batch: [setOp({ safeArea: ["top", "bottom", "left"] })] });
    expect(plan(toggleEdge("top", true), { id: "card" })).toMatchObject({ batch: [setOp({ safeArea: ["top"] })] });
  });

  it("turns an edge off, removes the field with the last one and does nothing when it is already so", () => {
    expect(plan(toggleEdge("top", false), { id: "card", safeArea: ["top", "left"] })).toMatchObject({ batch: [setOp({ safeArea: ["left"] })] });
    expect(plan(toggleEdge("top", false), { id: "card", safeArea: ["top"] })).toMatchObject({ batch: [unsetOp(["safeArea"])], label: "remove safe area of card" });
    expect(plan(toggleEdge("top", true), { id: "card", safeArea: ["top"] })).toMatchObject({ batch: [] });
    expect(plan(toggleEdge("top", false), { id: "card" })).toMatchObject({ batch: [] });
  });

  it("clears one compare key and keeps the other, removing the object only when nothing else is left", () => {
    expect(plan(clearCompare("position"), { id: "card", compare: { position: 2, size: 5 } })).toMatchObject({ batch: [unsetOp(["compare.position"])] });
    expect(plan(clearCompare("position"), { id: "card", compare: { position: 2 } })).toMatchObject({ batch: [unsetOp(["compare"])] });
    expect(plan(clearCompare("ignore"), { id: "card", compare: { ignore: true, size: 5 } })).toMatchObject({ batch: [unsetOp(["compare.ignore"])] });
    expect(plan(clearCompare("size"), { id: "card", compare: { ignore: false, size: 5 } })).toMatchObject({ batch: [unsetOp(["compare"])] });
    expect(plan(clearCompare("size"), { id: "card" })).toMatchObject({ batch: [] });
  });

  it("writes one padding side by its own key when the view has four values and the whole list otherwise", () => {
    expect(plan(setSide("layout.padding", 1, 4), { id: "card", layout: { padding: [1, 2, 3, 4] } })).toMatchObject({ batch: [setOp({ "layout.padding.1": 4 })] });
    expect(plan(setSide("layout.padding", 1, 4), { id: "card", layout: { padding: 8 } })).toMatchObject({ batch: [setOp({ "layout.padding": [8, 4, 8, 8] })] });
    expect(plan(setSide("radius", 2, 6), { id: "card" })).toMatchObject({ batch: [setOp({ radius: [0, 0, 6, 0] })] });
    expect(plan(setSide("radius", 2, 6, "reset"), { id: "card", radius: [1, 1, 1, 1] })).toMatchObject({ batch: [setOp({ "radius.2": 6 })], label: "reset radius of card" });
  });

  it("creates position, constraints, scroll and stroke only when the view has none, otherwise sets the one key", () => {
    expect(plan(setPositionKey("x", 5), { id: "card" })).toMatchObject({ batch: [setOp({ position: { x: 5, y: 0 } })] });
    expect(plan(setPositionKey("x", 5), { id: "card", position: { x: 1, y: 9 } })).toMatchObject({ batch: [setOp({ "position.x": 5 })] });
    expect(plan(setPositionKey("absolute", true), { id: "card" })).toMatchObject({ batch: [setOp({ position: { x: 0, y: 0, absolute: true } })] });
    expect(plan(setPositionKey("absolute", true), { id: "card", position: { x: 1, y: 9 } })).toMatchObject({ batch: [setOp({ "position.absolute": true })] });
    expect(plan(setConstraint("h", "right"), { id: "card" })).toMatchObject({ batch: [setOp({ constraints: { h: "right", v: "top" } })] });
    expect(plan(setConstraint("v", "bottom"), { id: "card", constraints: { h: "center", v: "top" } })).toMatchObject({ batch: [setOp({ "constraints.v": "bottom" })] });
    expect(plan(resetConstraint("h"), { id: "card" })).toMatchObject({ batch: [] });
    expect(plan(resetConstraint("h"), { id: "card", constraints: { h: "right", v: "top" } })).toMatchObject({ batch: [setOp({ "constraints.h": "left" })] });
    expect(plan(setScrollAxis("y"), { id: "card" })).toMatchObject({ batch: [setOp({ scroll: { axis: "y" } })] });
    expect(plan(setScrollAxis("both"), { id: "card", scroll: { axis: "y", y: 40 } })).toMatchObject({ batch: [setOp({ "scroll.axis": "both" })] });
    expect(plan(addStroke(), { id: "card" })).toMatchObject({ batch: [setOp({ stroke: { color: "#000000", width: 1 } })] });
    expect(plan(addStroke(), { id: "card", stroke: { color: "#FF0000", width: 3 } })).toMatchObject({ batch: [] });
  });

  it("changes the fill kind from the view's fill", () => {
    const gradient = { type: "linear", angle: 45, stops: [{ at: 0, color: "#111111" }, { at: 1, color: "#222222" }] };
    expect(plan(changeFillKind("solid"), { id: "card", fill: gradient })).toMatchObject({ batch: [setOp({ fill: "#111111" })] });
    expect(plan(changeFillKind("radial"), { id: "card", fill: gradient })).toMatchObject({ batch: [setOp({ fill: { type: "radial", stops: gradient.stops } })] });
    expect(plan(changeFillKind("none"), { id: "card", fill: gradient })).toMatchObject({ batch: [unsetOp(["fill"])] });
  });
});

describe("a plan on an element of a list", () => {
  const first = { type: "drop-shadow", x: 0, y: 2, blur: 8, spread: 0, color: "#00000040" };
  const second = { type: "layer-blur", radius: 4 };
  const later = (spec: ChangeSpec) => (node: Record<string, unknown> | null) => planOf(target, spec, undefined, "x")(viewOf(node));

  it("edits one key of the element at its index and keeps what another writer appended", () => {
    const node = { id: "card", effects: [first, second, { type: "layer-blur", radius: 9 }] };
    expect(plan(setElementKey("effects", 0, "blur", 12), node)).toMatchObject({ batch: [setOp({ "effects.0.blur": 12 })] });
    expect(plan(resetElementKey("effects", 0, "blur"), node)).toMatchObject({ label: "reset effects of card" });
  });

  it("takes what the person saw from the first evaluation, so the person's own earlier edit does not refuse the next one", () => {
    const evaluate = later(setElementKey("effects", 0, "y", 7));
    expect(evaluate({ id: "card", effects: [{ ...first, x: 5 }] })).toMatchObject({ batch: [setOp({ "effects.0.y": 7 })] });
    expect(evaluate({ id: "card", effects: [{ ...first, x: 5 }] })).toMatchObject({ batch: [setOp({ "effects.0.y": 7 })] });
    expect(evaluate({ id: "card", effects: [{ ...first, x: 5, y: 3 }] })).toMatchObject({ batch: [setOp({ "effects.0.y": 7 })] });
  });

  it("refuses when a later evaluation finds the element changed in another key, gone or the list shorter", () => {
    const changed = later(setElementKey("effects", 0, "blur", 12));
    changed({ id: "card", effects: [first] });
    expect(changed({ id: "card", effects: [{ ...first, x: 5 }] })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
    const gone = later(setElementKey("effects", 0, "blur", 12));
    gone({ id: "card", effects: [first] });
    expect(gone({ id: "card", effects: [second] })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
    const shorter = later(setElementKey("effects", 1, "radius", 8));
    shorter({ id: "card", effects: [first, second] });
    expect(shorter({ id: "card", effects: [first] })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
    expect(later(setElementKey("effects", 0, "blur", 12))({ id: "card" })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
  });

  it("removes an element from the view's list and unsets the list when it was the last", () => {
    expect(plan(removeElement("effects", 0), { id: "card", effects: [first, second] })).toMatchObject({ batch: [setOp({ effects: [second] })] });
    expect(plan(removeElement("effects", 0), { id: "card", effects: [first] })).toMatchObject({ batch: [unsetOp(["effects"])] });
    const removal = later(removeElement("effects", 0));
    removal({ id: "card", effects: [first] });
    expect(removal({ id: "card", effects: [second] })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
  });

  it("a removal after the person's own edit of the same element is not refused", () => {
    const removal = later(removeElement("effects", 0));
    expect(removal({ id: "card", effects: [{ ...first, blur: 3 }, second] })).toMatchObject({ batch: [setOp({ effects: [second] })] });
    expect(removal({ id: "card", effects: [{ ...first, blur: 3 }, second] })).toMatchObject({ batch: [setOp({ effects: [second] })] });
  });

  it("replaces and splices an element at its index", () => {
    const node = { id: "card", effects: [first, second] };
    expect(plan(replaceElement("effects", 1, "type", () => ({ type: "background-blur", radius: 4 })), node)).toMatchObject({ batch: [setOp({ "effects.1": { type: "background-blur", radius: 4 } })] });
    expect(plan(spliceElement("effects", 0, [{ a: 1 }, { a: 2 }]), node)).toMatchObject({ batch: [setOp({ effects: [{ a: 1 }, { a: 2 }, second] })] });
    const splice = later(spliceElement("effects", 0, [{ a: 1 }]));
    splice(node);
    expect(splice({ id: "card", effects: [second] })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
  });

  it("appends to the view's list, creating the effects list, and refuses to add a stop where the fill has none", () => {
    expect(plan(appendElement("effects", second), { id: "card", effects: [first] })).toMatchObject({ batch: [setOp({ effects: [first, second] })] });
    expect(plan(appendElement("effects", second), { id: "card" })).toMatchObject({ batch: [setOp({ effects: [second] })] });
    expect(plan(appendElement("fill.stops", { at: 1, color: "#fff" }), { id: "card", fill: { type: "linear", stops: [{ at: 0, color: "#000" }, { at: 1, color: "#111" }] } })).toMatchObject({
      batch: [setOp({ "fill.stops": [{ at: 0, color: "#000" }, { at: 1, color: "#111" }, { at: 1, color: "#fff" }] })],
    });
    expect(plan(appendElement("fill.stops", { at: 1, color: "#fff" }), { id: "card", fill: "#123456" })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
  });

  it("works on gradient stops too", () => {
    const stops = [{ at: 0, color: "#000" }, { at: 0.5, color: "#555" }, { at: 1, color: "#fff" }];
    const node = { id: "card", fill: { type: "linear", stops } };
    expect(plan(setElementKey("fill.stops", 1, "color", "#666"), node)).toMatchObject({ batch: [setOp({ "fill.stops.1.color": "#666" })] });
    expect(plan(removeElement("fill.stops", 1), node)).toMatchObject({ batch: [setOp({ "fill.stops": [stops[0], stops[2]] })] });
    const removal = later(removeElement("fill.stops", 1));
    removal(node);
    expect(removal({ id: "card", fill: { type: "linear", stops: [stops[0], { at: 0.2, color: "#555" }, stops[2]] } })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
  });
});

describe("a write that was inferred from equal sides", () => {
  it("writes all four padding values when the person chose the link, whatever the view holds", () => {
    expect(plan(setLinkedSides("layout.padding", 12, true), { id: "card", layout: { mode: "column", padding: [24, 24, 40, 24] } })).toMatchObject({ batch: [setOp({ "layout.padding": [12, 12, 12, 12] })] });
  });

  it("writes all four only while the view's sides are still equal or absent when the link was inferred", () => {
    expect(plan(setLinkedSides("layout.padding", 12, false), { id: "card", layout: { mode: "column", padding: [24, 24, 24, 24] } })).toMatchObject({ batch: [setOp({ "layout.padding": [12, 12, 12, 12] })] });
    expect(plan(setLinkedSides("layout.padding", 12, false), { id: "card", layout: { mode: "column" } })).toMatchObject({ batch: [setOp({ "layout.padding": [12, 12, 12, 12] })] });
    expect(plan(setLinkedSides("layout.padding", 12, false), { id: "card", layout: { mode: "column", padding: [24, 24, 40, 24] } })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
  });

  it("does the same for the uniform radius, which is one value", () => {
    expect(plan(setLinkedSides("radius", 6, true), { id: "card", radius: [8, 8, 12, 8] })).toMatchObject({ batch: [setOp({ radius: 6 })] });
    expect(plan(setLinkedSides("radius", 6, false), { id: "card", radius: [8, 8, 8, 8] })).toMatchObject({ batch: [setOp({ radius: 6 })] });
    expect(plan(setLinkedSides("radius", 6, false), { id: "card", radius: 8 })).toMatchObject({ batch: [setOp({ radius: 6 })] });
    expect(plan(setLinkedSides("radius", 6, false), { id: "card", radius: [8, 8, 12, 8] })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
  });
});

describe("a solid colour", () => {
  it("is written over a plain colour or a token reference and refused over anything else", () => {
    expect(plan(setSolidColor("#112233"), { id: "card", fill: "#FF0000" })).toMatchObject({ batch: [setOp({ fill: "#112233" })] });
    expect(plan(setSolidColor("{color.primary}"), { id: "card", fill: "{color.surface}" })).toMatchObject({ batch: [setOp({ fill: "{color.primary}" })] });
    const gradient = { type: "linear", angle: 0, stops: [{ at: 0, color: "#000" }, { at: 1, color: "#fff" }] };
    expect(plan(setSolidColor("#112233"), { id: "card", fill: gradient })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
    expect(plan(setSolidColor("#112233"), { id: "card" })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
  });
});
