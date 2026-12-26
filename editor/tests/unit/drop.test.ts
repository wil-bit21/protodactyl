import { describe, expect, it } from "vitest";
import type { Box, LayoutNode } from "../../src/panels/geometry";
import { dropTarget, EDIT_THE_COMPONENT, refuseTarget, type RawNode } from "../../src/tools/drop";

function lay(id: string, box: Box, children: LayoutNode[] = [], extra: Partial<LayoutNode> = {}): LayoutNode {
  return { id, type: "frame", box, size: { w: 1, h: 1 }, resolved: {}, tokens: {}, children, ...extra };
}

const raw: RawNode = {
  id: "root",
  type: "frame",
  layout: { mode: "column" },
  children: [
    { id: "header", type: "frame", layout: { mode: "none" }, children: [{ id: "logo", type: "rect" }] },
    {
      id: "list",
      type: "frame",
      layout: { mode: "column" },
      children: [
        { id: "a", type: "rect" },
        { id: "b", type: "rect" },
        { id: "c", type: "rect" },
      ],
    },
    { id: "row", type: "frame", layout: { mode: "row" }, children: [{ id: "r1", type: "rect" }, { id: "r2", type: "rect" }] },
    { id: "inst", type: "instance", component: "button" },
    { id: "scroller", type: "frame", layout: { mode: "column" }, scroll: { axis: "y" }, children: [{ id: "s1", type: "rect" }] },
  ],
};

const layout = lay("root", [0, 0, 400, 800], [
  lay("header", [0, 0, 400, 100], [lay("logo", [10, 10, 40, 40])]),
  lay("list", [0, 100, 400, 300], [lay("a", [0, 100, 400, 100]), lay("b", [0, 200, 400, 100]), lay("c", [0, 300, 400, 100])]),
  lay("row", [0, 400, 400, 100], [lay("r1", [0, 400, 100, 100]), lay("r2", [100, 400, 100, 100])]),
  lay("inst", [0, 500, 400, 50], [lay("inst.label", [0, 500, 400, 50])]),
  lay("scroller", [0, 550, 400, 200], [lay("s1", [0, 500, 400, 100])], { scroll: { axis: "y", y: 50 } }),
]);

const grab = { x: 10, y: 10 };

describe("drop_target_rules", () => {
  it("reorders by index inside a column and draws an insertion line", () => {
    const result = dropTarget({ raw, layout, dragged: "c", point: { x: 200, y: 120 }, grab, free: false });
    expect(result).toMatchObject({ kind: "reorder", parent: "list", anchor: { before: "a" }, index: 0 });
    if (result.kind !== "reorder") throw new Error("not a reorder");
    expect(result.line).toEqual({ x1: 0, y1: 100, x2: 400, y2: 100 });
    const between = dropTarget({ raw, layout, dragged: "a", point: { x: 200, y: 260 }, grab, free: false });
    expect(between).toMatchObject({ kind: "reorder", parent: "list", anchor: { before: "c" }, index: 1 });
    const end = dropTarget({ raw, layout, dragged: "a", point: { x: 200, y: 380 }, grab, free: false });
    expect(end).toMatchObject({ kind: "reorder", parent: "list", anchor: { end: true }, index: 2 });
  });

  it("reorders along the x axis inside a row", () => {
    expect(dropTarget({ raw, layout, dragged: "a", point: { x: 30, y: 450 }, grab, free: false })).toMatchObject({
      kind: "reorder",
      parent: "row",
      anchor: { before: "r1" },
      index: 0,
    });
    const middle = dropTarget({ raw, layout, dragged: "a", point: { x: 80, y: 450 }, grab, free: false });
    expect(middle).toMatchObject({ kind: "reorder", parent: "row", anchor: { before: "r2" }, index: 1 });
    if (middle.kind !== "reorder") throw new Error("not a reorder");
    expect(middle.line).toEqual({ x1: 100, y1: 400, x2: 100, y2: 500 });
  });

  it("places freely inside a none frame, relative to the frame", () => {
    expect(dropTarget({ raw, layout, dragged: "a", point: { x: 120, y: 40 }, grab, free: false })).toMatchObject({
      kind: "free",
      parent: "header",
      x: 110,
      y: 30,
    });
  });

  it("places freely with the modifier held, inside an auto layout frame", () => {
    expect(dropTarget({ raw, layout, dragged: "b", point: { x: 50, y: 150 }, grab, free: true })).toMatchObject({
      kind: "free",
      parent: "list",
      x: 40,
      y: 40,
    });
  });

  it("re-parents when the pointer is over another frame", () => {
    expect(dropTarget({ raw, layout, dragged: "logo", point: { x: 200, y: 250 }, grab, free: false })).toMatchObject({ kind: "reorder", parent: "list" });
    expect(dropTarget({ raw, layout, dragged: "r1", point: { x: 200, y: 50 }, grab, free: false })).toMatchObject({ kind: "free", parent: "header" });
  });

  it("adds the scroll offset inside a scroll container", () => {
    expect(dropTarget({ raw, layout, dragged: "a", point: { x: 60, y: 600 }, grab: { x: 0, y: 0 }, free: true })).toMatchObject({
      kind: "free",
      parent: "scroller",
      x: 60,
      y: 100,
    });
  });

  it("refuses the middle of an instance and reorders at its edges", () => {
    const middle = dropTarget({ raw, layout, dragged: "a", point: { x: 200, y: 525 }, grab, free: false });
    expect(middle).toMatchObject({ kind: "refused" });
    if (middle.kind !== "refused") throw new Error("not refused");
    expect(middle.reason).toContain(EDIT_THE_COMPONENT);
    expect(dropTarget({ raw, layout, dragged: "a", point: { x: 200, y: 504 }, grab, free: false })).toMatchObject({
      kind: "reorder",
      parent: "root",
      anchor: { before: "inst" },
    });
    expect(dropTarget({ raw, layout, dragged: "a", point: { x: 200, y: 546 }, grab, free: false })).toMatchObject({
      kind: "reorder",
      parent: "root",
      anchor: { before: "scroller" },
    });
  });

  it("treats a pointer over the dragged node's own descendants as its parent", () => {
    expect(dropTarget({ raw, layout, dragged: "list", point: { x: 200, y: 250 }, grab, free: false })).toMatchObject({ kind: "reorder", parent: "root" });
  });

  it("refuses a cycle, an instance parent and the root", () => {
    expect(refuseTarget(raw, "list", "a")).toBe('cannot move "list" into itself or one of its descendants');
    expect(refuseTarget(raw, "list", "list")).toBe('cannot move "list" into itself or one of its descendants');
    expect(refuseTarget(raw, "a", "inst")).toContain(EDIT_THE_COMPONENT);
    expect(refuseTarget(raw, "root", "list")).toBe("the root node cannot be moved");
    expect(refuseTarget(raw, "a", "row")).toBeNull();
  });
});
