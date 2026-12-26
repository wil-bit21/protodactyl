import { beforeAll, describe, expect, it, vi } from "vitest";
import { findNode, type Box } from "../../src/panels/geometry";
import { FRAME_TOO_SMALL, NOT_ON_SCREEN, planMove, planNudge } from "../../src/tools/plans";
import { ACROSS, broken, casesFrom, LAYERS, move, PARENTS, rect, requestFor, text, treeFor, type By, type Raw } from "./move-table";
import { realLayout, SHOWN, WASM_IS_BUILT, type RealLayout } from "./real-layout";

const T = { screen: "login", node: "it", state: null };

const COUNTS: Record<string, { all: number; empty: number }> = {
  free: { all: 484, empty: 44 },
  row: { all: 484, empty: 110 },
  column: { all: 484, empty: 66 },
  grid: { all: 484, empty: 66 },
  hug: { all: 484, empty: 154 },
  fill: { all: 484, empty: 110 },
  scroll: { all: 484, empty: 110 },
};

describe("a moved layer keeps the size it had on screen, checked on the real layout", () => {
  let real: RealLayout;

  beforeAll(async () => {
    if (!WASM_IS_BUILT) throw new Error("The renderer is not built, so this check cannot run. Run `npm run wasm` in editor/ first.");
    real = await realLayout();
  });

  for (const from of Object.keys(PARENTS)) {
    it(`from ${from}, into every kind of parent, by every kind of drag, for every sizing`, async () => {
      const wrong: string[] = [];
      const cases = casesFrom(from);
      let empty = 0;
      for (const { tag, root, to, by, words, refills } of cases) {
        const run = await move(real, root, "it", to, by);
        if (run.before[2] < 1 || run.before[3] < 1) {
          empty += 1;
          continue;
        }
        if (!run.kept) wrong.push(`${tag}: the trial changed the renderer`);
        if (!run.after) wrong.push(`${tag}: refused, ${run.refused}`);
        else if (broken(run.before, run.after, words, refills)) wrong.push(`${tag}: ${run.before.slice(2)} -> ${run.after.slice(2)} wrote ${JSON.stringify(run.sets)}`);
        else if (refills.some((axis) => `size.${axis}` in run.sets || run.sets.size)) wrong.push(`${tag}: fill was replaced, wrote ${JSON.stringify(run.sets)}`);
      }
      expect(wrong).toEqual([]);
      expect({ all: cases.length, empty }).toEqual(COUNTS[from]);
    }, 120000);
  }

  it("fill stays fill between two auto layouts, and becomes a size where it means nothing", async () => {
    const sets = async (from: string, to: string, layer: string, by: By = "layers") => (await move(real, treeFor(from, to, LAYERS[layer]), "it", "to", by)).sets;
    expect(await sets("row", "column", "fill width")).toEqual({});
    expect(await sets("column", "scroll", "fill both")).toEqual({});
    expect(await sets("column", "row", "text filling the width", "canvas")).toEqual({});
    expect(Object.keys(await sets("column", "hug", "fill height"))).toEqual(["size.h"]);
    expect(Object.keys(await sets("column", "free", "fill width"))).toEqual(["size.w"]);
    expect(Object.keys(await sets("free", "column", "fill width"))).toEqual(["size.w"]);
  });

  it("a hugging text nudged to the right edge does not wrap, and a vertical nudge writes no width", async () => {
    const label = { id: "it", ...text("Forgot your password?"), position: { x: 0, y: 0 } };
    const tree = (x: number) => ({
      id: "root",
      type: "frame",
      layout: { mode: "column" },
      size: { w: "fill", h: "fill" },
      children: [{ id: "from", type: "frame", layout: { mode: "none" }, size: { w: 380, h: 160 }, children: [{ ...label, position: { x, y: 0 } }] }],
    });
    const nudge = async (x: number, dx: number, dy: number) => {
      const { sender, layout } = await real.open(tree(x));
      const box = findNode(layout, "it")!.box;
      const holder = findNode(layout, "from")!.box;
      const seen = { box: [box[0] - holder[0], box[1] - holder[1], box[2], box[3]] as Box, shown: SHOWN };
      const outcome = planNudge(T, dx, dy, [holder[2], holder[3]], seen)(sender.view());
      if ("refused" in outcome) throw new Error(outcome.refused);
      real.renderer.apply(outcome.batch);
      return { before: box, after: findNode(real.show(), "it")!.box, keys: outcome.batch.flatMap((op) => Object.keys((op.set as Raw) ?? {})) };
    };
    const width = (await nudge(0, 1, 0)).before[2];
    const edge = Math.floor(380 - width);
    const over = await nudge(edge, 10, 0);
    expect(over.before[3]).toBe(32);
    expect(over.after[3]).toBe(32);
    expect(Math.round(over.after[0] - over.before[0])).toBe(10);
    expect((await nudge(edge, 0, 10)).keys).toEqual(["position.y"]);
    expect((await nudge(20, 10, 0)).keys).toEqual(["position.x"]);
  });

  it("lays out the layer's own place once, however many destinations the drag visits", async () => {
    const root = treeFor("row", "free", LAYERS["stretch across"]);
    const { sender, layout } = await real.open(root);
    const request = requestFor(root, layout, "it", "to", "canvas");
    const spy = vi.spyOn(real.renderer, "layout");
    const visit = (parent: string, memo: object) => {
      const before = spy.mock.calls.length;
      planMove(T, { ...request, parent, anchor: null, memo, place: request.place ?? { from: [0, 0, 70, 20], to: { x: 5, y: 5 }, parent: [300, 120], fromParent: [320, 90] } })(sender.view());
      return spy.mock.calls.length - before;
    };
    const alone = visit("to", {});
    const memo = {};
    visit("from", memo);
    expect(visit("to", memo)).toBe(alone - 1);
    spy.mockRestore();
  });

  it("writes nothing with the move when the size on screen stays the same", async () => {
    const same = async (from: string, to: string, layer: string) => (await move(real, treeFor(from, to, LAYERS[layer]), "it", "to", "layers")).sets;
    for (const [from, to] of [["row", "hug"], ["free", "row"], ["row", "free"], ["hug", "scroll"], ["free", "free"]]) {
      expect(await same(from, to, "fixed"), `${from} ${to}`).toEqual({});
      expect(await same(from, to, "hugging text"), `${from} ${to}`).toEqual({});
    }
    for (const layer of ["fill width", "fill width, scale", "stretch across", "scale", "fill both"]) expect(await same("free", "free", layer), layer).toEqual({});
    expect(await same("scroll", "scroll", "fill width")).toEqual({});
    expect(await same("row", "row", "fill height")).toEqual({});
  });

  it("the reviewed cases, by name", async () => {
    const drop = async (from: string, to: string, layer: Raw, by: By) => {
      const run = await move(real, treeFor(from, to, layer), "it", "to", by);
      return { before: run.before.slice(2), after: run.after!.slice(2), sets: run.sets };
    };
    for (const by of ["canvas", "layers"] as const) {
      for (const from of ["grid", "column"]) {
        const run = await drop(from, "free", rect({ h: 40 }), by);
        expect(run.before[0], from).toBeGreaterThan(100);
        expect(Math.abs(run.after[0] - run.before[0]), from).toBeLessThanOrEqual(0.5);
      }
      const wrapped = await drop("row", "free", text("Welcome home", ACROSS), by);
      expect(wrapped.before[1]).toBe(32);
      expect(wrapped.after[1]).toBe(32);
      const vanished = await drop("row", "hug", rect({ w: 60, h: "fill" }), by);
      expect(vanished.after).toEqual(vanished.before);
      expect(vanished.sets).toEqual({ "size.h": vanished.before[1] });
    }
  });

  describe("hugging words, whose lines depend on the room to the right of where they land", () => {
    const words = (h: string, extra: Raw = {}) => ({ id: "it", ...text("Forgot your password?", { constraints: { h, v: "top" }, ...extra }) });
    const free = (id: string, w: number, children: Raw[]) => ({ id, type: "frame", layout: { mode: "none" }, size: { w, h: 160 }, children });
    const tree = (...children: Raw[]) => ({ id: "root", type: "frame", layout: { mode: "column", gap: 4 }, size: { w: "fill", h: "fill" }, children });
    const dragTo = async (root: Raw, parent: string, x: number, y = 90) => {
      const { sender, layout } = await real.open(root);
      const from = root.children[0];
      const before = findNode(layout, "it")!.box;
      const holder = findNode(layout, from.id)!.box;
      const room = findNode(layout, parent)!.box;
      const place = {
        from: [before[0] - holder[0], before[1] - holder[1], before[2], before[3]] as [number, number, number, number],
        to: { x, y },
        parent: [room[2], room[3]] as [number, number],
        fromParent: [holder[2], holder[3]] as [number, number],
      };
      const outcome = planMove(T, { id: "it", parent, anchor: null, place, shown: SHOWN })(sender.view());
      if ("refused" in outcome) throw new Error(outcome.refused);
      real.renderer.apply(outcome.batch);
      const after = findNode(real.show(), "it")!.box;
      return { before, after, keys: outcome.batch.flatMap((op) => Object.keys((op.set as Raw) ?? {})) };
    };

    for (const h of ["left", "right", "center", "scale"]) {
      it(`${h}: never wraps anew, wherever it is dropped, in its own frame or another`, async () => {
        for (const parent of ["from", "to"]) {
          for (const x of [-60, 0, 40, 100, 200, 300]) {
            const run = await dragTo(tree(free("from", 380, [words(h, { position: { x: 0, y: 0 } })]), free("to", 380, [])), parent, x);
            expect(run.before[3]).toBe(32);
            expect(broken(run.before, run.after, true), `${parent} ${x}: ${run.before} ${run.after}`).toBe(false);
          }
        }
      });
    }

    it("a text that was already wrapped keeps its lines, and a vertical move of it writes no width", async () => {
      const narrow = () => tree(free("from", 140, [words("left", { position: { x: 0, y: 0 } })]), free("to", 380, []));
      const across = await dragTo(narrow(), "to", 20);
      expect(across.before[3]).toBeGreaterThan(32);
      expect(broken(across.before, across.after, true)).toBe(false);
      const down = await dragTo(narrow(), "from", 0, 40);
      expect(down.after.slice(2)).toEqual(down.before.slice(2));
      expect(down.keys).toEqual(["position.y"]);
    });

    it("a hugging frame that wraps its layers keeps its width in a wider place", async () => {
      const chips = () => ({
        id: "it",
        type: "frame",
        layout: { mode: "wrap", gap: 6 },
        position: { x: 0, y: 0 },
        children: ["one", "two", "three"].map((id) => ({ id, type: "rect", size: { w: 60, h: 20 }, fill: "#999999" })),
      });
      const run = await dragTo(tree(free("from", 140, [chips()]), free("to", 380, [])), "to", 20);
      expect(run.after.slice(2)).toEqual(run.before.slice(2));
    });

    it("a share keeps half pixels", async () => {
      const layer = { id: "it", ...rect({ w: 40, h: 60 }, { constraints: { h: "left", v: "scale" }, position: { x: 0, y: 0 } }) };
      const run = await dragTo(tree(free("from", 380, [layer]), { ...free("to", 380, []), size: { w: 380, h: 57 } }), "to", 20, 5);
      expect(Math.abs(run.after[3] - run.before[3])).toBeLessThanOrEqual(0.05);
    });

    it("keeps hugging where there is room", async () => {
      expect((await dragTo(tree(free("from", 380, [words("left", { position: { x: 0, y: 0 } })]), free("to", 380, [])), "to", 60)).keys).not.toContain("size");
      expect((await dragTo(tree(free("from", 380, [words("left", { position: { x: 0, y: 0 } })])), "from", 60)).keys).toEqual(["position.x", "position.y"]);
    });
  });

  it("a height lost for another reason does not add a pixel to the width", async () => {
    const run = await move(real, treeFor("free", "hug", text("Hi", { size: { h: "fill" } })), "it", "to", "layers");
    expect(broken(run.before, run.after!, true)).toBe(false);
    const filled = await move(real, treeFor("row", "free", text("Hi", { size: { w: "fill", h: "fill" } })), "it", "to", "layers");
    expect(filled.sets).toEqual({ "size.w": Math.ceil(filled.before[2]), "size.h": Math.round(filled.before[3]) });
  });

  it("a share is refused in a frame with no room even when a smallest size hides the loss", async () => {
    const layer = pinned({ w: 50, h: 20, minW: 24 }, "scale");
    expect((await move(real, pair(layer, FREE, { ...NARROW, size: { w: 0, h: 60 } }), "it", "to", "layers")).refused).toBe(FRAME_TOO_SMALL("to"));
  });

  it("a filling text dropped by Ctrl in a frame that shrinks to nothing gets the next whole pixel, not one more", async () => {
    const root = {
      id: "root",
      type: "frame",
      layout: { mode: "column" },
      size: { w: "fill", h: "fill" },
      children: [
        {
          id: "from",
          type: "frame",
          layout: { mode: "column" },
          size: { w: "hug", h: "hug" },
          children: [
            { id: "to", type: "frame", layout: { mode: "none" }, size: { w: "fill", h: 90 }, children: [] },
            { id: "it", ...text("Hi", { size: { w: "fill" } }) },
          ],
        },
      ],
    };
    const run = await move(real, root, "it", "to", "ctrl");
    expect(run.sets["size.w"]).toBe(Math.ceil(run.before[2]));
  });

  it("a wrapping frame that gets a width gets its height too when its layers flow anew", async () => {
    const chips = {
      id: "it",
      type: "frame",
      layout: { mode: "wrap" },
      children: [
        { id: "one", type: "rect", size: { w: "fill", h: 20 }, fill: "#999999" },
        { id: "two", ...text("Forgot your password?") },
        { id: "three", type: "rect", size: { w: 60, h: 20 }, fill: "#999999" },
      ],
    };
    for (const width of [120, 200, 260, 300]) {
      for (const by of ["ctrl", "canvas"] as const) {
        const run = await move(real, pair(chips, { ...COLUMN, size: { w: width, h: "hug" } }, FREE), "it", "to", by);
        expect(broken(run.before, run.after!, false), `${width} ${by}: ${run.before} ${run.after}`).toBe(false);
      }
    }
  });

  it("an inset keeps half pixels", async () => {
    const run = await move(real, pair(pinned({ w: 40, h: 61.5 }, "left", "top-bottom"), COLUMN, FREE), "it", "to", "layers");
    expect(Math.abs(run.after![3] - run.before[3])).toBeLessThanOrEqual(0.05);
  });

  it("a filling frame that wraps its layers is not left a fraction too narrow for them", async () => {
    const chips = {
      id: "it",
      type: "frame",
      layout: { mode: "wrap" },
      size: { w: "fill" },
      children: ["one", "two"].map((id) => ({ id, type: "rect", size: { w: 60.15, h: 20 }, fill: "#999999" })),
    };
    const run = await move(real, pair(chips, { ...COLUMN, size: { w: 120.3, h: 90 } }, FREE), "it", "to", "layers");
    expect(run.before.slice(2)[1]).toBe(20);
    expect(run.sets["size.w"]).toBeGreaterThan(120.3);
    expect(broken(run.before, run.after!, false)).toBe(false);
  });

  it("a hidden frame beside the layer's own frame does not change the size it is measured at", async () => {
    const root = {
      id: "root",
      type: "frame",
      layout: { mode: "row" },
      size: { w: "fill", h: "fill" },
      children: [
        { id: "from", type: "frame", layout: { mode: "none" }, size: { w: "fill", h: 50 }, children: [{ id: "it", ...rect({ h: 14 }, ACROSS), position: { x: 20, y: 10 } }] },
        { id: "to", type: "frame", layout: { mode: "column" }, size: { w: 150, h: 50 }, visible: false, children: [] },
      ],
    };
    const { sender, layout } = await real.open(root);
    const width = findNode(layout, "it")!.box[2];
    const outcome = planMove(T, { id: "it", parent: "to", anchor: { end: true }, shown: SHOWN })(sender.view());
    expect(outcome).toMatchObject({ batch: [{ op: "node.mv" }, { op: "node.set", set: { "size.w": Math.round(width) } }] });
  });

  it("a share of a frame that has no height left is refused, not written as zero", async () => {
    const root = {
      id: "root",
      type: "frame",
      layout: { mode: "column" },
      size: { w: "fill", h: "fill" },
      children: [{ id: "from", type: "frame", layout: { mode: "row" }, size: { w: "fill", h: "hug" }, children: [{ id: "it", ...rect({ w: 120, h: 20 }, { constraints: { h: "left", v: "scale" } }) }] }],
    };
    expect((await move(real, root, "it", "from", "ctrl")).refused).toBe(FRAME_TOO_SMALL("from"));
  });

  const FREE = { layout: { mode: "none" }, size: { w: 400, h: 160 } };
  const COLUMN = { layout: { mode: "column" }, size: { w: 372, h: 200 } };
  const NARROW = { layout: { mode: "none" }, size: { w: 120, h: 60 } };
  const pinned = (size: Raw | null, h: string, v = "top", position: Raw | null = { x: 80, y: 20 }) => rect(size, { constraints: { h, v }, ...(position ? { position } : {}) });
  const pair = (layer: Raw, from: Raw, to: Raw): Raw => ({
    id: "root",
    type: "frame",
    layout: { mode: "column" },
    size: { w: "fill", h: "fill" },
    children: [
      { id: "from", type: "frame", ...structuredClone(from), children: [{ id: "it", ...structuredClone(layer) }] },
      { id: "to", type: "frame", ...structuredClone(to), children: [] },
    ],
  });
  const dropped = async (layer: Raw, from: Raw, to: Raw) => (await move(real, pair(layer, from, to), "it", "to", "layers")).sets;

  it("writes the value that suits the new parent: pixels in auto layout, an inset or a share in a free frame", async () => {
    expect(await dropped(pinned({ h: 24 }, "left-right"), FREE, COLUMN)).toEqual({ "size.w": 240 });
    expect(await dropped(pinned({ w: 30 }, "left", "top-bottom"), FREE, COLUMN)).toEqual({ "size.h": 120 });
    expect(await dropped(pinned(null, "left-right", "top-bottom"), FREE, COLUMN)).toEqual({ size: { w: 240, h: 120 } });
    expect(await dropped(pinned({ w: 50, h: 20 }, "scale"), FREE, COLUMN)).toEqual({ "size.w": 200 });
    expect(await dropped(pinned({ w: "fill", h: 20 }, "left"), FREE, COLUMN)).toEqual({ "size.w": 320 });
    expect(await dropped(pinned({ w: 120, h: 20 }, "left-right", "top", null), COLUMN, FREE)).toEqual({ position: { x: 140, y: 0 } });
    expect(await dropped(pinned({ w: 30, h: 60 }, "left", "top-bottom"), COLUMN, FREE)).toEqual({ "position.y": 50 });
    expect(await dropped(pinned({ w: 200, h: 20 }, "scale"), COLUMN, FREE)).toEqual({ "size.w": 50 });
    expect(await dropped(pinned({ w: 40, h: 40 }, "left", "scale"), COLUMN, FREE)).toEqual({ "size.h": 25 });
  });

  it("a stretched or shared layer keeps its size in a frame narrower than itself", async () => {
    expect(await dropped(pinned({ h: 24 }, "left-right"), FREE, NARROW)).toEqual({ "position.x": -60 });
    expect(await dropped(pinned({ w: 50, h: 20 }, "scale"), FREE, NARROW)).toEqual({ "size.w": 166.67 });
    expect(await dropped(pinned({ h: 24 }, "left-right"), FREE, { ...NARROW, visible: false })).toEqual({ "position.x": -60 });
    expect(await dropped(pinned({ h: 24 }, "left-right"), FREE, { ...NARROW, size: { w: 0, h: 60 } })).toEqual({ "position.x": -120 });
  });

  it("only a share of a frame with no width is refused", async () => {
    const run = await move(real, pair(pinned({ w: 50, h: 20 }, "scale"), FREE, { ...NARROW, size: { w: 0, h: 60 } }), "it", "to", "layers");
    expect(run.refused).toBe(FRAME_TOO_SMALL("to"));
  });

  it("the plan that runs again after an agent's change measures the new files", async () => {
    const layer = pinned({ w: 100, h: 20 }, "left-right", "top", null);
    const plan = planMove(T, { id: "it", parent: "to", anchor: { end: true }, shown: SHOWN, memo: {} });
    expect(plan((await real.open(pair(layer, COLUMN, FREE))).sender.view())).toMatchObject({ batch: [{}, { set: { position: { x: 150, y: 0 } } }] });
    expect(plan((await real.open(pair({ ...layer, size: { w: 200, h: 20 } }, COLUMN, FREE))).sender.view())).toMatchObject({ batch: [{}, { set: { position: { x: 100, y: 0 } } }] });
  });

  it("a move that cannot be measured is refused when it would lose a size, and goes on when it cannot", () => {
    const plan = (layer: Raw) => {
      const screen = { root: pair(layer, FREE, COLUMN) };
      return planMove(T, { id: "it", parent: "to", anchor: { end: true }, shown: SHOWN })({ file: () => screen, node: () => null, trial: () => null });
    };
    expect(plan(pinned({ h: 24 }, "left-right"))).toMatchObject({ refused: NOT_ON_SCREEN("it") });
    expect(plan(pinned({ w: 40, h: 24 }, "left"))).toMatchObject({ batch: [{ op: "node.mv" }] });
  });

  it("between two auto layouts too, a layer sized by its parent is not moved unmeasured", () => {
    const plan = (layer: Raw) => {
      const screen = { root: pair(layer, COLUMN, COLUMN) };
      return planMove(T, { id: "it", parent: "to", anchor: { end: true }, shown: SHOWN })({ file: () => screen, node: () => null, trial: () => null });
    };
    for (const layer of [rect({ h: 20 }), rect({ w: 40 }), rect({ w: "fill", h: 20 }), rect(null), text("Hi", { size: { w: "fill" } })]) {
      expect(plan(layer), JSON.stringify(layer)).toMatchObject({ refused: NOT_ON_SCREEN("it") });
    }
    for (const layer of [rect({ w: 40, h: 20 }), text("Hi"), { type: "icon", src: "check" }, { type: "frame", children: [text("Hi", { id: "label" })] }]) {
      expect(plan(layer), JSON.stringify(layer)).toMatchObject({ batch: [{ op: "node.mv" }] });
    }
  });

  it("lays out once per destination and file version, however many frames the drag has", async () => {
    const root = treeFor("row", "free", LAYERS["stretch across"]);
    const { sender, layout } = await real.open(root);
    const request = requestFor(root, layout, "it", "to", "canvas");
    const memo = {};
    const spy = vi.spyOn(real.renderer, "layout");
    const plan = (x: number) => planMove(T, { ...request, memo, place: { ...request.place!, to: { x, y: 5 } } })(sender.view());
    plan(10);
    const first = spy.mock.calls.length;
    expect(first).toBeGreaterThan(0);
    for (let x = 11; x < 30; x += 1) plan(x);
    expect(spy.mock.calls.length).toBe(first);
    sender.preview([{ op: "node.set", screen: "login", id: "two", set: { opacity: 0.5 } }]);
    plan(31);
    expect(spy.mock.calls.length).toBe(first);
    spy.mockRestore();
  });

  it("a new place among the same layers does not lay out again", async () => {
    const { sender } = await real.open(treeFor("free", "row", LAYERS["stretch across"]));
    const memo = {};
    const spy = vi.spyOn(real.renderer, "layout");
    const plan = (anchor: { before: string } | { end: true }) => planMove(T, { id: "it", parent: "to", anchor, shown: SHOWN, memo })(sender.view());
    plan({ end: true });
    const first = spy.mock.calls.length;
    expect(plan({ before: "two" })).toMatchObject({ batch: [{ op: "node.mv", index: 0 }, { op: "node.set" }] });
    expect(spy.mock.calls.length).toBe(first);
    spy.mockRestore();
  });
});
