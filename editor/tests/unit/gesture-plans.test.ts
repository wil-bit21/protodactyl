import { describe, expect, it } from "vitest";
import type { EditTarget } from "../../src/edit-target";
import type { PlanOutcome, View } from "../../src/ops";
import { resizeBox, type HandleDir } from "../../src/panels/geometry";
import { planAddIcon, planAddImage, planAddInstance, planAddText, planDraw, planMove, planNudge, planResize } from "../../src/tools/plans";

type Raw = Record<string, any>;

function screenWith(node: Raw, parentLayout: Raw = { mode: "none" }): Raw {
  return { id: "login", root: { id: "root", type: "frame", layout: { mode: "column" }, children: [{ id: "host", type: "frame", layout: parentLayout, children: [node] }] } };
}

function viewOf(screen: Raw): View {
  const find = (node: Raw, id: string): Raw | null => {
    if (node.id === id) return node;
    for (const child of node.children ?? []) {
      const found = find(child, id);
      if (found) return found;
    }
    return null;
  };
  return { file: (path) => (path === "screens/login.json" ? screen : null), node: (_s, id) => find(screen.root, id) };
}

const T = (node: string): EditTarget => ({ screen: "login", node, state: null });

function written(outcome: PlanOutcome): Record<string, unknown> {
  if ("refused" in outcome) throw new Error(outcome.refused);
  const sets: Record<string, unknown> = {};
  for (const op of outcome.batch) if (op.op === "node.set") Object.assign(sets, op.set as Record<string, unknown>);
  return sets;
}

const DIRS: HandleDir[] = ["n", "ne", "e", "se", "s", "sw", "w", "nw"];
const FROM: [number, number, number, number] = [100, 100, 200, 100];
const PARENT: [number, number] = [400, 300];

const EXPECTED: Record<HandleDir, Record<string, number>> = {
  e: { "size.w": 220 },
  w: { "size.w": 180, "position.x": 120 },
  s: { "size.h": 110 },
  n: { "size.h": 90, "position.y": 110 },
  se: { "size.w": 220, "size.h": 110 },
  nw: { "size.w": 180, "size.h": 90, "position.x": 120, "position.y": 110 },
  ne: { "size.w": 220, "size.h": 90, "position.y": 110 },
  sw: { "size.w": 180, "size.h": 110, "position.x": 120 },
};

function box(dir: HandleDir) {
  return resizeBox(dir, FROM, 20, 10, false);
}

function resizeNode(overrides: Raw = {}): Raw {
  return { id: "dot", type: "rect", size: { w: 200, h: 100 }, position: { x: 100, y: 100, absolute: true }, ...overrides };
}

describe("resize writes only the axes the handle changed", () => {
  for (const dir of DIRS) {
    const touchesW = dir.includes("e") || dir.includes("w");
    const touchesH = dir.includes("n") || dir.includes("s");

    it(`${dir}: on the view it started from`, () => {
      const plan = planResize(T("dot"), { from: FROM, to: box(dir), parent: PARENT });
      expect(written(plan(viewOf(screenWith(resizeNode()))))).toEqual(EXPECTED[dir]);
    });

    it(`${dir}: after the agent changed the other axes`, () => {
      const node = resizeNode({
        size: { w: touchesW ? 200 : 150, h: touchesH ? 100 : 77 },
        position: { x: dir.includes("w") ? 100 : 333, y: dir.includes("n") ? 100 : 444, absolute: true },
      });
      const plan = planResize(T("dot"), { from: FROM, to: box(dir), parent: PARENT });
      expect(written(plan(viewOf(screenWith(node))))).toEqual(EXPECTED[dir]);
    });

    for (const word of ["fill", "hug"]) {
      it(`${dir}: leaves a ${word} on the other axis alone`, () => {
        const node = resizeNode({ size: { w: touchesW ? 200 : word, h: touchesH ? 100 : word } });
        const plan = planResize(T("dot"), { from: FROM, to: box(dir), parent: PARENT });
        expect(written(plan(viewOf(screenWith(node))))).toEqual(EXPECTED[dir]);
      });
    }
  }

  it("turns a fill or hug on the dragged axis into the new number", () => {
    const plan = planResize(T("dot"), { from: FROM, to: box("e"), parent: PARENT });
    expect(written(plan(viewOf(screenWith(resizeNode({ size: { w: "fill", h: 100 } })))))).toEqual({ "size.w": 220 });
    const tall = planResize(T("dot"), { from: FROM, to: box("s"), parent: PARENT });
    expect(written(tall(viewOf(screenWith(resizeNode({ size: { w: 200, h: "hug" } })))))).toEqual({ "size.h": 110 });
  });

  it("adds the agent's width to the drag when the agent resized the same axis", () => {
    const plan = planResize(T("dot"), { from: FROM, to: box("e"), parent: PARENT });
    expect(written(plan(viewOf(screenWith(resizeNode({ size: { w: 260, h: 100 } })))))).toEqual({ "size.w": 280 });
  });

  it("writes no position in auto layout, and only the size axis that moved", () => {
    const node = resizeNode({ position: undefined, size: { w: "fill", h: 40 } });
    const plan = planResize(T("dot"), { from: FROM, to: box("w"), parent: PARENT });
    expect(written(plan(viewOf(screenWith(node, { mode: "column" }))))).toEqual({ "size.w": 180 });
  });

  it("writes only the dragged axis when the node has no size", () => {
    const node = resizeNode({ size: undefined, position: undefined });
    const plan = planResize(T("dot"), { from: FROM, to: box("e"), parent: PARENT });
    expect(written(plan(viewOf(screenWith(node, { mode: "column" }))))).toEqual({ size: { w: 220 } });
    const tall = planResize(T("dot"), { from: FROM, to: box("s"), parent: PARENT });
    expect(written(tall(viewOf(screenWith(node, { mode: "column" }))))).toEqual({ size: { h: 110 } });
  });
});

function flatten(value: Record<string, unknown>, prefix = ""): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const [key, entry] of Object.entries(value)) {
    const path = prefix ? `${prefix}.${key}` : key;
    if (entry && typeof entry === "object" && !Array.isArray(entry)) Object.assign(out, flatten(entry as Record<string, unknown>, path));
    else out[path] = entry;
  }
  return out;
}

describe("a resize gives the node only the keys of the axis that was dragged", () => {
  const SHAPES: Record<string, Raw | undefined> = {
    "no size": undefined,
    "width only": { w: 200 },
    "height only": { h: 100 },
    "both": { w: 200, h: 100 },
  };

  for (const [shape, size] of Object.entries(SHAPES)) {
    for (const dir of DIRS) {
      it(`${dir} on a node with ${shape}`, () => {
        const node = resizeNode({ size });
        const plan = planResize(T("dot"), { from: FROM, to: box(dir), parent: PARENT });
        expect(flatten(written(plan(viewOf(screenWith(node)))))).toEqual(EXPECTED[dir]);
      });
    }
  }

  it("never adds a size to a node in auto layout that has none, beyond the dragged axis", () => {
    const node = resizeNode({ size: undefined, position: undefined });
    for (const dir of DIRS) {
      const plan = planResize(T("dot"), { from: FROM, to: box(dir), parent: PARENT });
      const keys = Object.keys(flatten(written(plan(viewOf(screenWith(node, { mode: "column" })))))).sort();
      const expected = [dir.includes("e") || dir.includes("w") ? "size.w" : null, dir.includes("n") || dir.includes("s") ? "size.h" : null].filter(Boolean);
      expect(keys).toEqual(expected.sort());
    }
  });
});

describe("a stretched axis", () => {
  const PAGE: [number, number] = [400, 160];

  function stretched(axis: "x" | "y", inset = 60): Raw {
    return {
      id: "bar",
      type: "rect",
      size: axis === "x" ? { w: 200, h: 40 } : { w: 40, h: 40 },
      position: { x: axis === "x" ? 100 : 20, y: axis === "y" ? inset : 20, absolute: true },
      constraints: axis === "x" ? { h: "left-right", v: "top" } : { h: "left", v: "top-bottom" },
    };
  }

  it("a move writes nothing on that axis and still writes the other", () => {
    const sideways = planMove(T("bar"), { id: "bar", parent: "host", anchor: null, place: { from: [100, 20, 200, 40], to: { x: 140, y: 20 }, parent: PARENT, fromParent: PARENT } });
    expect(written(sideways(viewOf(screenWith(stretched("x")))))).toEqual({});
    const diagonal = planMove(T("bar"), { id: "bar", parent: "host", anchor: null, place: { from: [100, 20, 200, 40], to: { x: 140, y: 50 }, parent: PARENT, fromParent: PARENT } });
    expect(written(diagonal(viewOf(screenWith(stretched("x")))))).toEqual({ "position.y": 50 });
    const down = planMove(T("bar"), { id: "bar", parent: "host", anchor: null, place: { from: [20, 60, 40, 40], to: { x: 20, y: 95 }, parent: PAGE, fromParent: PAGE } });
    expect(written(down(viewOf(screenWith(stretched("y")))))).toEqual({});
  });

  it("a nudge writes nothing on that axis", () => {
    expect(written(planNudge(T("bar"), 1, 0, PARENT)(viewOf(screenWith(stretched("x")))))).toEqual({});
    expect(written(planNudge(T("bar"), 0, 10, PAGE)(viewOf(screenWith(stretched("y")))))).toEqual({});
    expect(written(planNudge(T("bar"), 1, 10, PARENT)(viewOf(screenWith(stretched("x")))))).toEqual({ "position.y": 30 });
  });

  it("both handles of the axis write the same mirrored inset", () => {
    const east = planResize(T("bar"), { from: [100, 20, 200, 40], to: [100, 20, 220, 40], parent: PARENT });
    const west = planResize(T("bar"), { from: [100, 20, 200, 40], to: [80, 20, 220, 40], parent: PARENT });
    expect(written(east(viewOf(screenWith(stretched("x")))))).toEqual({ "position.x": 80 });
    expect(written(west(viewOf(screenWith(stretched("x")))))).toEqual({ "position.x": 80 });
    const south = planResize(T("bar"), { from: [20, 60, 40, 40], to: [20, 60, 40, 55], parent: PAGE });
    const north = planResize(T("bar"), { from: [20, 60, 40, 40], to: [20, 45, 40, 55], parent: PAGE });
    expect(written(south(viewOf(screenWith(stretched("y")))))).toEqual({ "position.y": 45 });
    expect(written(north(viewOf(screenWith(stretched("y")))))).toEqual({ "position.y": 45 });
  });

  it("an inward drag grows the inset", () => {
    const east = planResize(T("bar"), { from: [100, 20, 200, 40], to: [100, 20, 180, 40], parent: PARENT });
    expect(written(east(viewOf(screenWith(stretched("x")))))).toEqual({ "position.x": 120 });
  });

  it("the inset stops at 0 on the way out", () => {
    const wide = planResize(T("bar"), { from: [100, 20, 200, 40], to: [0, 20, 500, 40], parent: PARENT });
    expect(written(wide(viewOf(screenWith(stretched("x")))))).toEqual({ "position.x": 0 });
  });

  it("the node never falls below 1 px", () => {
    const crush = planResize(T("bar"), { from: [20, 60, 40, 40], to: [20, 60, 40, 1], parent: PAGE });
    const value = written(crush(viewOf(screenWith(stretched("y")))))["position.y"] as number;
    expect(PAGE[1] - 2 * value).toBeGreaterThanOrEqual(1);
    expect(PAGE[1] - 2 * value).toBeLessThanOrEqual(2);
  });

  it("a 35 px move down never collapses the box", () => {
    const plan = planMove(T("bar"), { id: "bar", parent: "host", anchor: null, place: { from: [20, 60, 40, 40], to: { x: 20, y: 95 }, parent: PAGE, fromParent: PAGE } });
    const sets = written(plan(viewOf(screenWith(stretched("y")))));
    expect(sets["position.y"]).toBeUndefined();
  });

  it("a stretched axis in auto layout is a plain size", () => {
    const node = { ...stretched("x"), position: undefined };
    const plan = planResize(T("bar"), { from: [100, 20, 200, 40], to: [100, 20, 220, 40], parent: PARENT });
    expect(written(plan(viewOf(screenWith(node, { mode: "column" }))))).toEqual({ "size.w": 220 });
  });
});

describe("a resize stops at the limits the file holds when the plan runs", () => {
  const run = (to: [number, number, number, number], overrides: Raw) => written(planResize(T("dot"), { from: FROM, to, parent: PARENT })(viewOf(screenWith(resizeNode(overrides)))));

  it("a maximum an agent added during the drag stops the width", () => {
    expect(run([100, 100, 220, 100], { size: { w: 200, h: 100, maxW: 210 } })).toEqual({ "size.w": 210 });
  });

  it("the agent's wider node plus the drag stops at the maximum", () => {
    expect(run([100, 100, 210, 100], { size: { w: 205, h: 100, maxW: 210 } })).toEqual({ "size.w": 210 });
  });

  it("a west drag past the maximum keeps the right edge where it was", () => {
    expect(run([80, 100, 220, 100], { size: { w: 200, h: 100, maxW: 210 } })).toEqual({ "size.w": 210, "position.x": 90 });
  });

  it("a north drag past the minimum keeps the bottom edge where it was", () => {
    expect(run([100, 110, 200, 90], { size: { w: 200, h: 100, minH: 95 } })).toEqual({ "size.h": 95, "position.y": 105 });
  });

  it("a right-anchored node moves its inset only by what the width really grew", () => {
    const overrides = { size: { w: 205, h: 100, maxW: 210 }, constraints: { h: "right", v: "top" } };
    expect(run([100, 100, 210, 100], overrides)).toEqual({ "size.w": 210, "position.x": 95 });
  });

  it("a drag starts from the size on screen when the file holds a size past the limit", () => {
    expect(run([100, 100, 180, 100], { size: { w: 300, h: 100, maxW: 200 } })).toEqual({ "size.w": 180 });
    expect(run([100, 100, 220, 100], { size: { w: 120, h: 100, minW: 200 } })).toEqual({ "size.w": 220 });
    expect(run([120, 100, 180, 100], { size: { w: 300, h: 100, maxW: 200 } })).toEqual({ "size.w": 180, "position.x": 120 });
  });

  it("a size inside the limits is written as dragged", () => {
    expect(run([80, 100, 220, 100], { size: { w: 200, h: 100, minW: 50, maxW: 400 } })).toEqual({ "size.w": 220, "position.x": 80 });
  });
});

describe("taking a fill node out of the flow keeps its size", () => {
  it("writes the laid-out width where the node was fill", () => {
    const node = { id: "dot", type: "rect", size: { w: "fill", h: 40 } };
    const plan = planMove(T("dot"), { id: "dot", parent: "host", anchor: null, place: { from: [0, 20, 300, 40], to: { x: 80, y: 30 }, parent: PARENT, fromParent: PARENT } });
    expect(written(plan(viewOf(screenWith(node, { mode: "column" }))))).toEqual({ position: { x: 80, y: 30, absolute: true }, "size.w": 300 });
  });

  it("writes the laid-out height where the node was fill", () => {
    const node = { id: "dot", type: "rect", size: { w: 40, h: "fill" } };
    const plan = planMove(T("dot"), { id: "dot", parent: "host", anchor: null, place: { from: [0, 20, 40, 120], to: { x: 80, y: 30 }, parent: PARENT, fromParent: PARENT } });
    expect(written(plan(viewOf(screenWith(node, { mode: "column" }))))).toEqual({ position: { x: 80, y: 30, absolute: true }, "size.h": 120 });
  });

  it("gives a stretched node the inset that keeps the width it had in the flow", () => {
    const node = { id: "dot", type: "rect", size: { w: 120, h: 30 }, constraints: { h: "left-right", v: "top" } };
    const plan = planMove(T("dot"), { id: "dot", parent: "host", anchor: null, place: { from: [0, 20, 120, 30], to: { x: 80, y: 30 }, parent: PARENT, fromParent: PARENT } });
    expect(written(plan(viewOf(screenWith(node, { mode: "column" }))))).toEqual({ position: { x: 140, y: 30, absolute: true } });
  });

  it("gives a node stretched top to bottom the inset that keeps its height", () => {
    const node = { id: "dot", type: "rect", size: { w: 40, h: 100 }, constraints: { h: "left", v: "top-bottom" } };
    const plan = planMove(T("dot"), { id: "dot", parent: "host", anchor: null, place: { from: [0, 20, 40, 100], to: { x: 80, y: 30 }, parent: PARENT, fromParent: PARENT } });
    expect(written(plan(viewOf(screenWith(node, { mode: "column" }))))).toEqual({ position: { x: 80, y: 100, absolute: true } });
  });

  it("never gives a one pixel node an inset that closes it", () => {
    const node = { id: "dot", type: "rect", size: { w: 1, h: 30 }, constraints: { h: "left-right", v: "top" } };
    const plan = planMove(T("dot"), { id: "dot", parent: "host", anchor: null, place: { from: [0, 20, 1, 30], to: { x: 80, y: 30 }, parent: PARENT, fromParent: PARENT } });
    expect(written(plan(viewOf(screenWith(node, { mode: "column" }))))).toEqual({ position: { x: 199.5, y: 30, absolute: true } });
  });

  it("keeps an odd width, and a width larger than the frame, to the pixel", () => {
    const run = (width: number) => {
      const node = { id: "dot", type: "rect", size: { w: width, h: 30 }, constraints: { h: "left-right", v: "top" } };
      return written(planMove(T("dot"), { id: "dot", parent: "host", anchor: null, place: { from: [0, 20, width, 30], to: { x: 80, y: 30 }, parent: PARENT, fromParent: PARENT } })(viewOf(screenWith(node, { mode: "column" }))));
    };
    expect(run(121)).toEqual({ position: { x: 139.5, y: 30, absolute: true } });
    expect(run(500)).toEqual({ position: { x: -50, y: 30, absolute: true } });
  });
});

describe("limits on a stretched axis bound the mirrored inset", () => {
  const bar = (axis: "x" | "y", size: Raw, inset = 100): Raw => ({
    id: "bar",
    type: "rect",
    size,
    position: { x: axis === "x" ? inset : 20, y: axis === "y" ? inset : 20, absolute: true },
    constraints: axis === "x" ? { h: "left-right", v: "top" } : { h: "left", v: "top-bottom" },
  });
  const SIDE: [number, number] = [400, 400];
  const across = (node: Raw, from: number, to: number) => {
    const start = (400 - from) / 2;
    const run = (x: number) => written(planResize(T("bar"), { from: [start, 20, from, 40], to: [x, 20, to, 40], parent: SIDE })(viewOf(screenWith(node))));
    const east = run(start);
    expect(run(start + from - to)).toEqual(east);
    return east;
  };

  it("a maximum stops both edges together, from either handle", () => {
    expect(across(bar("x", { h: 40, maxW: 220 }), 200, 220)).toEqual({ "position.x": 90 });
    expect(across(bar("x", { h: 40, maxW: 220 }), 200, 300)).toEqual({ "position.x": 90 });
  });

  it("a minimum stops both edges together, from either handle", () => {
    expect(across(bar("x", { h: 40, minW: 160 }), 200, 160)).toEqual({ "position.x": 120 });
    expect(across(bar("x", { h: 40, minW: 160 }), 200, 1)).toEqual({ "position.x": 120 });
  });

  it("the same top to bottom", () => {
    const run = (size: Raw, to: number) => written(planResize(T("bar"), { from: [20, 100, 40, 200], to: [20, 100, 40, to], parent: SIDE })(viewOf(screenWith(bar("y", size)))));
    expect(run({ w: 40, maxH: 220 }, 300)).toEqual({ "position.y": 90 });
    expect(run({ w: 40, minH: 160 }, 1)).toEqual({ "position.y": 120 });
  });

  it("starts from the size on screen when the stored inset is past the limit", () => {
    expect(across(bar("x", { h: 40, maxW: 220 }, 50), 220, 200)).toEqual({ "position.x": 110 });
  });

  it("an outward drag of a layer wider than its frame never makes it narrower", () => {
    expect(across(bar("x", { h: 40 }, -10), 420, 430)).toEqual({});
    expect(across(bar("x", { h: 40 }, -10), 420, 415)).toEqual({ "position.x": -5 });
  });
});

describe("a scaled axis holds a share of a free frame and pixels in auto layout", () => {
  const scaled = (size: Raw, overrides: Raw = {}): Raw => ({ id: "dot", type: "rect", size, constraints: { h: "scale", v: "top" }, position: { x: 25, y: 20, absolute: true }, ...overrides });
  const resize = (node: Raw, from: [number, number, number, number], to: [number, number, number, number], mode = "none") =>
    written(planResize(T("dot"), { from, to, parent: PARENT })(viewOf(screenWith(node, { mode }))));
  const leave = (node: Raw, from: [number, number, number, number]) =>
    written(planMove(T("dot"), { id: "dot", parent: "host", anchor: null, place: { from, to: { x: 80, y: 30 }, parent: PARENT, fromParent: PARENT } })(viewOf(screenWith(node, { mode: "column" }))));

  it("a resize in auto layout writes pixels", () => {
    expect(resize(scaled({ w: 200, h: 40 }, { position: undefined }), [0, 0, 200, 40], [0, 0, 240, 40], "column")).toEqual({ "size.w": 240 });
    expect(resize(scaled({ w: "fill", h: 40 }, { position: undefined }), [0, 0, 400, 40], [0, 0, 380, 40], "column")).toEqual({ "size.w": 380 });
    const tall = { ...scaled({ w: 40, h: 90 }, { position: undefined }), constraints: { h: "left", v: "scale" } };
    expect(resize(tall, [0, 0, 40, 90], [0, 0, 40, 100], "column")).toEqual({ "size.h": 100 });
  });

  it("leaving auto layout turns pixels and fill into a share, and leaves hug alone", () => {
    expect(leave(scaled({ w: 100, h: 40 }, { position: undefined }), [0, 0, 100, 40])).toEqual({ position: { x: 20, y: 30, absolute: true }, "size.w": 25 });
    expect(leave(scaled({ w: "fill", h: 40 }, { position: undefined }), [0, 0, 400, 40])).toEqual({ position: { x: 20, y: 30, absolute: true } });
    expect(leave(scaled({ w: "fill", h: 40 }, { position: undefined }), [0, 0, 300, 40])).toEqual({ position: { x: 20, y: 30, absolute: true }, "size.w": 75 });
    expect(leave(scaled({ w: "hug", h: 40 }, { position: undefined }), [0, 0, 100, 40])).toEqual({ position: { x: 20, y: 30, absolute: true } });
    const tall = { ...scaled({ w: 40, h: 60 }, { position: undefined }), constraints: { h: "left", v: "scale" } };
    expect(leave(tall, [0, 0, 40, 60])).toEqual({ position: { x: 80, y: 10, absolute: true }, "size.h": 20 });
  });

  it("a re-plan on the agent's smaller share stops at one pixel", () => {
    expect(resize(scaled({ w: 10, h: 40 }), [100, 20, 200, 40], [100, 20, 1, 40])).toEqual({ "size.w": 0.25 });
    expect(resize(scaled({ w: 10, h: 40 }), [100, 20, 200, 40], [299, 20, 1, 40])).toEqual({ "size.w": 0.25, "position.x": 34.75 });
  });

  it("the smallest share still covers a whole pixel", () => {
    const share = written(planResize(T("dot"), { from: [90, 20, 180, 40], to: [90, 20, 1, 40], parent: [364, 160] })(viewOf(screenWith(scaled({ w: 50, h: 40 })))))["size.w"] as number;
    expect((share / 100) * 364).toBeGreaterThanOrEqual(1);
  });

  it("pixel limits bound the share, and a drag starts from the size on screen", () => {
    expect(resize(scaled({ w: 50, h: 40, maxW: 100 }), [100, 20, 100, 40], [100, 20, 50, 40])).toEqual({ "size.w": 12.5 });
    expect(resize(scaled({ w: 50, h: 40, maxW: 220 }), [100, 20, 200, 40], [100, 20, 300, 40])).toEqual({ "size.w": 55 });
    expect(resize(scaled({ w: 50, h: 40, minW: 100 }), [100, 20, 200, 40], [100, 20, 20, 40])).toEqual({ "size.w": 25 });
  });
});

describe("a layer that was already placed does not count as leaving the flow", () => {
  const place = (from: [number, number, number, number], to: { x: number; y: number }, parent: [number, number] = PARENT) => ({ from, to, parent, fromParent: PARENT });

  it("a fill layer with no stored position keeps its fill when it is dragged in a free frame", () => {
    const wide = { id: "dot", type: "rect", size: { w: "fill", h: 40 } };
    const move = (to: { x: number; y: number }) => written(planMove(T("dot"), { id: "dot", parent: "host", anchor: null, place: place([0, 0, 400, 40], to) })(viewOf(screenWith(wide))));
    expect(move({ x: 0, y: 105 })).toEqual({ position: { x: 0, y: 105 } });
    expect(move({ x: 30, y: 105 })).toEqual({ position: { x: 0, y: 105 } });
    expect(move({ x: 30, y: 0 })).toEqual({});
  });

  it("an absolute layer in auto layout keeps its width in another frame", () => {
    const drop = (node: Raw, from: [number, number, number, number]) => {
      const screen = screenWith(node, { mode: "column" });
      screen.root.children.push({ id: "other", type: "frame", layout: { mode: "none" }, children: [] });
      return written(planMove(T("dot"), { id: "dot", parent: "other", anchor: null, place: place(from, { x: 50, y: 30 }, [600, 160]) })(viewOf(screen)));
    };
    const position = { x: 16, y: 10, absolute: true };
    expect(drop({ id: "dot", type: "rect", size: { w: "fill", h: 40 }, position }, [16, 10, 384, 40])).toEqual({ "position.x": 50, "position.y": 30, "size.w": 384 });
    expect(drop({ id: "dot", type: "rect", size: { h: 40 }, position, constraints: { h: "left-right", v: "top" } }, [16, 10, 368, 40])).toEqual({ "position.x": 116, "position.y": 30 });
  });
});

describe("a placed node dropped into a smaller free frame keeps its size", () => {
  const SMALL: [number, number] = [120, 90];
  const drop = (node: Raw, from: [number, number, number, number], to: { x: number; y: number }, parent: [number, number] = SMALL) => {
    const screen = screenWith(node);
    screen.root.children.push({ id: "small", type: "frame", layout: { mode: "none" }, children: [] });
    return written(planMove(T("dot"), { id: "dot", parent: "small", anchor: null, place: { from, to, parent, fromParent: PARENT } })(viewOf(screen)));
  };

  it("a stretched node gets the inset that keeps its size, past the edges if it must", () => {
    const across = resizeNode({ size: { h: 40 }, constraints: { h: "left-right", v: "top" } });
    expect(drop(across, [100, 100, 200, 40], { x: 10, y: 30 })).toEqual({ "position.x": -40, "position.y": 30 });
    expect(drop(across, [100, 100, 200, 40], { x: 10, y: 30 }, [300, 90])).toEqual({ "position.x": 50, "position.y": 30 });
    expect(drop(across, [100, 100, 200, 40], { x: 10, y: 30 }, PARENT)).toEqual({ "position.y": 30 });
    const down = resizeNode({ size: { w: 40 }, constraints: { h: "left", v: "top-bottom" } });
    expect(drop(down, [100, 100, 40, 100], { x: 10, y: 30 })).toEqual({ "position.x": 10, "position.y": -5 });
  });

  it("a fill node keeps its fill only where it still reaches the edge at the same size", () => {
    const wide = resizeNode({ size: { w: "fill", h: 40 } });
    expect(drop(wide, [100, 100, 300, 40], { x: 119.8, y: 30 })).toEqual({ "position.x": 120, "position.y": 30, "size.w": 300 });
    expect(drop(wide, [100, 100, 300, 40], { x: 20, y: 30 }, [320, 90])).toEqual({ "position.x": 20, "position.y": 30 });
    const tall = resizeNode({ size: { w: 40, h: "fill" } });
    expect(drop(tall, [100, 100, 40, 200], { x: 10, y: 89.7 })).toEqual({ "position.x": 10, "position.y": 90, "size.h": 200 });
    const right = resizeNode({ size: { w: "fill", h: 40 }, constraints: { h: "right", v: "top" } });
    expect(drop(right, [0, 100, 300, 40], { x: -299.8, y: 30 })).toEqual({ "position.x": 120, "position.y": 30, "size.w": 300 });
  });
});

describe("a placed node that fills an axis from one edge", () => {
  const filled = (overrides: Raw = {}): Raw => ({ id: "dot", type: "rect", size: { w: "fill", h: 40 }, position: { x: 20, y: 20, absolute: true }, ...overrides });
  const moved = (node: Raw, to: { x: number; y: number }, from: [number, number, number, number] = [20, 20, 380, 40]) =>
    written(planMove(T("dot"), { id: "dot", parent: "host", anchor: null, place: { from, to, parent: PARENT, fromParent: PARENT } })(viewOf(screenWith(node))));

  it("a move along the filled axis writes nothing, so the width never changes", () => {
    expect(moved(filled(), { x: 80, y: 20 })).toEqual({});
    expect(moved(filled(), { x: 80, y: 50 })).toEqual({ "position.y": 50 });
  });

  it("the same from the right edge and on the vertical axis", () => {
    expect(moved(filled({ constraints: { h: "right", v: "top" } }), { x: 60, y: 20 }, [0, 20, 380, 40])).toEqual({});
    const tall = filled({ size: { w: 40, h: "fill" } });
    expect(moved(tall, { x: 20, y: 90 }, [20, 20, 40, 280])).toEqual({});
    expect(moved(tall, { x: 50, y: 90 }, [20, 20, 40, 280])).toEqual({ "position.x": 50 });
  });

  it("a nudge along the filled axis writes nothing", () => {
    expect(written(planNudge(T("dot"), 1, 0, PARENT)(viewOf(screenWith(filled()))))).toEqual({});
    expect(written(planNudge(T("dot"), 10, 1, PARENT)(viewOf(screenWith(filled()))))).toEqual({ "position.y": 21 });
  });

  it("a centred fill node has no second edge and moves", () => {
    const node = filled({ constraints: { h: "center", v: "top" }, position: { x: 0, y: 20, absolute: true } });
    expect(moved(node, { x: 30, y: 20 }, [0, 20, 400, 40])).toEqual({ "position.x": 30 });
  });

  it("a resize from either edge turns the fill into a number, as before", () => {
    const east = planResize(T("dot"), { from: [20, 20, 380, 40], to: [20, 20, 300, 40], parent: PARENT });
    expect(written(east(viewOf(screenWith(filled()))))).toEqual({ "size.w": 300 });
    const west = planResize(T("dot"), { from: [20, 20, 380, 40], to: [100, 20, 300, 40], parent: PARENT });
    expect(written(west(viewOf(screenWith(filled()))))).toEqual({ "size.w": 300, "position.x": 100 });
  });
});

describe("a nudge writes the position and nothing else", () => {
  it("does not add the absolute flag to a node in a none frame", () => {
    const node = { id: "dot", type: "rect", size: { w: 40, h: 40 }, position: { x: 20, y: 90 } };
    expect(written(planNudge(T("dot"), 1, 0, PARENT)(viewOf(screenWith(node))))).toEqual({ "position.x": 21 });
  });

  it("does not add it when the node has no position yet", () => {
    const node = { id: "dot", type: "rect", size: { w: 40, h: 40 } };
    expect(written(planNudge(T("dot"), 1, 0, PARENT)(viewOf(screenWith(node))))).toEqual({ position: { x: 1, y: 0 } });
  });
});

const ANCHORS = {
  x: { start: "left", end: "right", stretch: "left-right", center: "center", scale: "scale" },
  y: { start: "top", end: "bottom", stretch: "top-bottom", center: "center", scale: "scale" },
} as const;

type AnchorName = keyof typeof ANCHORS.x;
const ANCHOR_NAMES: AnchorName[] = ["start", "end", "stretch", "center", "scale"];

function constrained(axis: "x" | "y", anchor: AnchorName): Raw {
  const scale = anchor === "scale";
  const size = scale ? 50 : 200;
  return {
    id: "pin",
    type: "rect",
    size: { w: size, h: size },
    position: { x: scale ? 25 : 100, y: scale ? 25 : 100, absolute: true },
    constraints: axis === "x" ? { h: ANCHORS.x[anchor], v: "top" } : { h: "left", v: ANCHORS.y[anchor] },
  };
}

const SQUARE: [number, number, number, number] = [100, 100, 200, 200];
const SQUARE_PARENT: [number, number] = [400, 400];

const KEY = { x: { pos: "position.x", size: "size.w" }, y: { pos: "position.y", size: "size.h" } } as const;

describe("a resize follows the constraint", () => {
  const WEST: Record<AnchorName, [number | null, number | null]> = {
    start: [120, 180],
    end: [null, 180],
    stretch: [120, null],
    center: [110, 180],
    scale: [30, 45],
  };
  const EAST: Record<AnchorName, [number | null, number | null]> = {
    start: [null, 220],
    end: [80, 220],
    stretch: [80, null],
    center: [110, 220],
    scale: [null, 55],
  };

  for (const axis of ["x", "y"] as const) {
    for (const anchor of ANCHOR_NAMES) {
      it(`${axis} ${anchor}: the west or north edge`, () => {
        const to: [number, number, number, number] = axis === "x" ? [120, 100, 180, 200] : [100, 120, 200, 180];
        const plan = planResize(T("pin"), { from: SQUARE, to, parent: SQUARE_PARENT });
        const [position, size] = WEST[anchor];
        const expected: Record<string, number> = {};
        if (position !== null) expected[KEY[axis].pos] = position;
        if (size !== null) expected[KEY[axis].size] = size;
        expect(written(plan(viewOf(screenWith(constrained(axis, anchor)))))).toEqual(expected);
      });

      it(`${axis} ${anchor}: the east or south edge`, () => {
        const to: [number, number, number, number] = axis === "x" ? [100, 100, 220, 200] : [100, 100, 200, 220];
        const plan = planResize(T("pin"), { from: SQUARE, to, parent: SQUARE_PARENT });
        const [position, size] = EAST[anchor];
        const expected: Record<string, number> = {};
        if (position !== null) expected[KEY[axis].pos] = position;
        if (size !== null) expected[KEY[axis].size] = size;
        expect(written(plan(viewOf(screenWith(constrained(axis, anchor)))))).toEqual(expected);
      });
    }
  }
});

describe("a free move writes only the axis that moved and follows the constraint", () => {
  const FROM_BOX: [number, number, number, number] = [20, 100, 30, 30];
  const MOVED: Record<AnchorName, number | null> = { start: 60, end: -20, stretch: null, center: 60, scale: 30 };
  const MOVED_Y: Record<AnchorName, number | null> = { start: 130, end: 70, stretch: null, center: 130, scale: 110 };
  const only = (key: string, value: number | null) => (value === null ? {} : { [key]: value });

  function pin(axis: "x" | "y", anchor: AnchorName): Raw {
    return {
      id: "pin",
      type: "rect",
      size: { w: 30, h: 30 },
      position: { x: 20, y: 100, absolute: true },
      constraints: axis === "x" ? { h: ANCHORS.x[anchor], v: "top" } : { h: "left", v: ANCHORS.y[anchor] },
    };
  }

  for (const anchor of ANCHOR_NAMES) {
    it(`x ${anchor}: a drag of 40 to the right`, () => {
      const plan = planMove(T("pin"), { id: "pin", parent: "host", anchor: null, place: { from: FROM_BOX, to: { x: 60, y: 100 }, parent: PARENT, fromParent: PARENT } });
      expect(written(plan(viewOf(screenWith(pin("x", anchor)))))).toEqual(only("position.x", MOVED[anchor]));
    });

    it(`y ${anchor}: a drag of 30 down`, () => {
      const plan = planMove(T("pin"), { id: "pin", parent: "host", anchor: null, place: { from: FROM_BOX, to: { x: 20, y: 130 }, parent: PARENT, fromParent: PARENT } });
      expect(written(plan(viewOf(screenWith(pin("y", anchor)))))).toEqual(only("position.y", MOVED_Y[anchor]));
    });
  }

  it("keeps an agent's change to the axis that did not move", () => {
    const node = { id: "dot", type: "rect", size: { w: 40, h: 40 }, position: { x: 20, y: 90, absolute: true } };
    const plan = planMove(T("dot"), { id: "dot", parent: "host", anchor: null, place: { from: [20, 20, 40, 40], to: { x: 80, y: 20 }, parent: PARENT, fromParent: PARENT } });
    expect(written(plan(viewOf(screenWith(node))))).toEqual({ "position.x": 80 });
  });

  it("keeps an agent's change to the other axis when the node sits in a none frame without the absolute flag", () => {
    const node = { id: "dot", type: "rect", size: { w: 40, h: 40 }, position: { x: 20, y: 90 } };
    const plan = planMove(T("dot"), { id: "dot", parent: "host", anchor: null, place: { from: [20, 20, 40, 40], to: { x: 80, y: 20 }, parent: PARENT, fromParent: PARENT } });
    expect(written(plan(viewOf(screenWith(node))))).toEqual({ "position.x": 80 });
  });

  it("adds the drag to the agent's value on the axis that moved", () => {
    const node = { id: "dot", type: "rect", size: { w: 40, h: 40 }, position: { x: 50, y: 20, absolute: true } };
    const plan = planMove(T("dot"), { id: "dot", parent: "host", anchor: null, place: { from: [20, 20, 40, 40], to: { x: 80, y: 20 }, parent: PARENT, fromParent: PARENT } });
    expect(written(plan(viewOf(screenWith(node))))).toEqual({ "position.x": 110 });
  });

  it("writes both axes and the absolute flag when the node was not placed, or changes parent", () => {
    const flowing = { id: "dot", type: "rect", size: { w: 40, h: 40 } };
    const same = planMove(T("dot"), { id: "dot", parent: "host", anchor: null, place: { from: [20, 20, 40, 40], to: { x: 80, y: 30 }, parent: PARENT, fromParent: PARENT } });
    expect(written(same(viewOf(screenWith(flowing, { mode: "column" }))))).toEqual({ position: { x: 80, y: 30, absolute: true } });
    const right = { ...flowing, constraints: { h: "right", v: "top" } };
    const moved = planMove(T("dot"), { id: "dot", parent: "host", anchor: null, place: { from: [20, 20, 40, 40], to: { x: 80, y: 30 }, parent: PARENT, fromParent: PARENT } });
    expect(written(moved(viewOf(screenWith(right, { mode: "column" }))))).toEqual({ position: { x: 280, y: 30, absolute: true } });
  });
});

describe("a nudge writes only the axis it moves and follows the constraint", () => {
  const X: Record<AnchorName, number | null> = { start: 101, end: 99, stretch: null, center: 101, scale: 25.25 };

  for (const anchor of ANCHOR_NAMES) {
    it(`x ${anchor}`, () => {
      const node = { ...constrained("x", anchor), size: { w: 30, h: 30 }, position: { x: anchor === "scale" ? 25 : 100, y: 77, absolute: true } };
      const value = X[anchor];
      expect(written(planNudge(T("pin"), 1, 0, PARENT)(viewOf(screenWith(node))))).toEqual(value === null ? {} : { "position.x": value });
    });
  }

  it("keeps the agent's value on the other axis, and leaves a fill or hug size alone", () => {
    const node = { id: "dot", type: "rect", size: { w: "fill", h: "hug" }, position: { x: 5, y: 250, absolute: true }, constraints: { h: "center", v: "top" } };
    expect(written(planNudge(T("dot"), 0, 10, PARENT)(viewOf(screenWith(node))))).toEqual({ "position.y": 260 });
    expect(written(planNudge(T("dot"), -1, 0, PARENT)(viewOf(screenWith(node))))).toEqual({ "position.x": 4 });
  });
});

describe("a created node is reported by the id that was posted", () => {
  const empty = () => viewOf({ id: "login", root: { id: "root", type: "frame", layout: { mode: "column" }, children: [] } });
  const withFirst = () =>
    viewOf({ id: "login", root: { id: "root", type: "frame", layout: { mode: "column" }, children: [{ id: "frame-1", type: "frame" }] } });

  it("follows the last evaluation after a re-plan", () => {
    const created: { id: string | null } = { id: null };
    const plan = planDraw(T("root"), { type: "frame", parent: "root", box: { x: 0, y: 0, w: 10, h: 10 }, created });
    plan(empty());
    expect(created.id).toBe("frame-1");
    plan(withFirst());
    expect(created.id).toBe("frame-2");
  });

  it("covers text, instance, icon and image", () => {
    const created: { id: string | null } = { id: null };
    planAddText(T("root"), { parent: "root", text: "Hi", created })(withFirst());
    expect(created.id).toBe("text-1");
    planAddInstance(T("root"), { parent: "root", component: "button", created })(withFirst());
    expect(created.id).toBe("button-1");
    planAddIcon(T("root"), { parent: "root", name: "search", created })(withFirst());
    expect(created.id).toBe("icon-1");
    planAddImage(T("root"), { parent: "root", created })(withFirst());
    expect(created.id).toBe("image-1");
  });
});
