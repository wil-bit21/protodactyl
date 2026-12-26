import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { registerEditRoute } from "../../src/edit-target";
import type { LayoutNode } from "../../src/panels/geometry";
import { cancelPreview, preview, sendPlan, view, type Plan, type SendResult } from "../../src/ops";
import { project, resetStore, select, selection } from "../../src/store";
import { createToolController } from "../../src/tools/draw";
import { insertIcon, insertImage } from "../../src/tools/instance";
import { createSelectController, nudgeNode, type ToolOverlay } from "../../src/tools/select";
import { cancelText, textDraft } from "../../src/tools/text";
import { canvasAlert, resetTools, showAlert } from "../../src/tools/tool-state";

vi.mock("../../src/ops", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../src/ops")>();
  return { ...actual, sendPlan: vi.fn(), preview: vi.fn(), cancelPreview: vi.fn() };
});

type Raw = Record<string, any>;

function lay(id: string, box: [number, number, number, number], children: LayoutNode[] = [], type = "frame"): LayoutNode {
  return { id, type, box, size: { w: box[2], h: box[3] }, resolved: {}, tokens: {}, children };
}

const layout = lay("root", [0, 0, 400, 600], [
  lay("list", [0, 0, 400, 200], [lay("a", [0, 0, 400, 40], [], "rect"), lay("b", [0, 48, 400, 40], [], "rect")]),
  lay("canvas-box", [0, 200, 400, 160], [lay("dot", [20, 220, 40, 40], [], "rect"), lay("limited", [200, 220, 40, 40], [], "rect"),
    lay("bar", [100, 300, 200, 40], [], "rect"),
    lay("tall", [320, 220, 40, 120], [], "rect"),
  ]),
  lay("submit", [0, 380, 400, 48], [lay("submit.label", [150, 390, 100, 20], [], "text")]),
  lay("fill-box", [0, 440, 400, 60], [lay("wide", [40, 450, 360, 20], [], "rect")]),
]);

const screen: Raw = {
  id: "login",
  root: {
    id: "root",
    type: "frame",
    layout: { mode: "column" },
    children: [
      {
        id: "list",
        type: "frame",
        layout: { mode: "column" },
        children: [
          { id: "a", type: "rect", size: { w: "fill", h: 40 } },
          { id: "b", type: "rect", size: { w: "fill", h: 40 } },
        ],
      },
      {
        id: "canvas-box",
        type: "frame",
        layout: { mode: "none" },
        children: [
          { id: "dot", type: "rect", size: { w: 40, h: 40 }, position: { x: 20, y: 20, absolute: true } },
          { id: "limited", type: "rect", size: { w: 40, h: 40, minW: 30, maxW: 60, minH: 35 }, position: { x: 200, y: 20, absolute: true } },
          { id: "bar", type: "rect", position: { x: 100, y: 100, absolute: true }, constraints: { h: "left-right", v: "top" }, size: { h: 40 } },
          { id: "tall", type: "rect", position: { x: 320, y: 20, absolute: true }, constraints: { h: "left", v: "top-bottom" }, size: { w: 40 } },
        ],
      },
      { id: "submit", type: "instance", component: "button" },
      {
        id: "fill-box",
        type: "frame",
        layout: { mode: "none" },
        children: [{ id: "wide", type: "rect", size: { w: "fill", h: 20 }, position: { x: 40, y: 10, absolute: true } }],
      },
    ],
  },
};

const ok: SendResult = { ok: true, projectRev: "p", changed: [], fileRevs: {}, entry: null };

let frames: Array<() => void> = [];

function flush(): void {
  const run = frames;
  frames = [];
  for (const frame of run) frame();
}

function pointer(x: number, y: number, init: Partial<PointerEvent> = {}): PointerEvent {
  return { button: 0, clientX: x, clientY: y, ctrlKey: false, metaKey: false, shiftKey: false, ...init } as PointerEvent;
}

const at = (x: number, y: number) => ({ point: { x, y }, zoom: 1 });

function open(node: string | null = null) {
  project.value = {
    projectRev: "p1",
    manifest: {},
    tokens: {},
    screens: {},
    components: {},
    flows: null,
    files: { "screens/login.json": screen },
    reports: [],
    imports: [],
    skipped: { reports: 0, imports: 0 },
    fileRevs: {},
  };
  selection.value = { screen: "login", state: null, mode: null, device: null, node };
}

function controller(onSelect = vi.fn()) {
  const overlays: ToolOverlay[] = [];
  const picker = createSelectController({ getLayout: () => layout, onSelect: (id) => (onSelect(id), select({ node: id })), setOverlay: (overlay) => overlays.push(overlay) });
  return { picker, onSelect, overlays };
}

beforeEach(() => {
  resetStore();
  resetTools();
  frames = [];
  vi.stubGlobal("requestAnimationFrame", (callback: () => void) => {
    frames.push(callback);
    return frames.length;
  });
  vi.stubGlobal("cancelAnimationFrame", (handle: number) => {
    frames[handle - 1] = () => {};
  });
  vi.mocked(sendPlan).mockReset();
  vi.mocked(sendPlan).mockResolvedValue(ok);
  vi.mocked(preview).mockReset();
  vi.mocked(cancelPreview).mockReset();
});

afterEach(() => {
  vi.unstubAllGlobals();
});

function plan(call = 0): Plan {
  return vi.mocked(sendPlan).mock.calls[call][0];
}

function written(outcome: ReturnType<Plan>): Record<string, unknown> {
  if ("refused" in outcome) throw new Error(outcome.refused);
  const sets: Record<string, unknown> = {};
  for (const op of outcome.batch) if (op.op === "node.set") Object.assign(sets, op.set as Record<string, unknown>);
  return sets;
}

describe("Escape cancels every gesture", () => {
  it("a move: nothing is posted on release", () => {
    open();
    const { picker } = controller();
    picker.down(pointer(30, 230), at(30, 230));
    picker.move(pointer(60, 230), at(60, 230));
    flush();
    expect(preview).toHaveBeenCalledTimes(1);
    picker.cancel();
    picker.up(pointer(60, 230), at(60, 230));
    expect(sendPlan).not.toHaveBeenCalled();
    expect(cancelPreview).toHaveBeenCalled();
  });

  it("a reorder: nothing is posted on release", () => {
    open();
    const { picker } = controller();
    picker.down(pointer(200, 20), at(200, 20));
    picker.move(pointer(200, 70), at(200, 70));
    flush();
    picker.cancel();
    picker.up(pointer(200, 70), at(200, 70));
    expect(sendPlan).not.toHaveBeenCalled();
  });

  it("a draw: nothing is posted on release", () => {
    open("list");
    const overlays: ToolOverlay[] = [];
    const creator = createToolController({ getLayout: () => layout, setOverlay: (overlay) => overlays.push(overlay), tool: () => "rect" });
    creator.down(pointer(50, 50), at(50, 50));
    creator.move(pointer(120, 120), at(120, 120));
    creator.cancel();
    creator.up(pointer(120, 120), at(120, 120));
    expect(sendPlan).not.toHaveBeenCalled();
    expect(overlays.at(-1)).toEqual({ guides: [], line: null, container: null, draw: null });
  });
});

describe("a press on the canvas while new text is being typed", () => {
  it("only finishes that text and opens no second box", () => {
    open("list");
    const creator = createToolController({ getLayout: () => layout, setOverlay: () => {}, tool: () => "text" });
    creator.down(pointer(50, 50), at(50, 50));
    creator.up(pointer(50, 50), at(50, 50));
    expect(textDraft.value).not.toBeNull();
    expect(creator.down(pointer(200, 300), at(200, 300))).toBe(true);
    cancelText();
    creator.up(pointer(200, 300), at(200, 300));
    expect(textDraft.value).toBeNull();
  });
});

describe("a resize stops at the limits the node carries", () => {
  function drag(dir: "e" | "s", dx: number, dy: number) {
    open("limited");
    const { picker } = controller();
    picker.beginResize(dir, { x: 240, y: 260 });
    picker.moveResize(pointer(240 + dx, 260 + dy), { x: 240 + dx, y: 260 + dy });
    flush();
    picker.endResize(pointer(240 + dx, 260 + dy), { x: 240 + dx, y: 260 + dy });
    return written(plan()(view()));
  }

  it("the minimum width", () => {
    expect(drag("e", -40, 0)).toEqual({ "size.w": 30 });
  });

  it("the maximum width", () => {
    expect(drag("e", 80, 0)).toEqual({ "size.w": 60 });
  });

  it("the minimum height", () => {
    expect(drag("s", 0, -30)).toEqual({ "size.h": 35 });
  });

  it("the preview shows the same value", () => {
    drag("e", 80, 0);
    const batch = vi.mocked(preview).mock.calls.at(-1)?.[0] as Array<{ set: Record<string, unknown> }>;
    expect(batch[0].set).toEqual({ "size.w": 60 });
  });
});

describe("a stretched layer", () => {
  it("tells the person once per drag, writes nothing, and previews no move", () => {
    open();
    const { picker } = controller();
    picker.down(pointer(150, 320), at(150, 320));
    picker.move(pointer(190, 320), at(190, 320));
    flush();
    expect(canvasAlert.value).toMatchObject({ message: "This layer stretches left to right. Change its constraint to move it sideways.", kind: "note" });
    expect(preview).not.toHaveBeenCalled();
    showAlert("canvas", null);
    picker.move(pointer(230, 320), at(230, 320));
    flush();
    expect(canvasAlert.value).toBeNull();
    picker.up(pointer(230, 320), at(230, 320));
    expect(sendPlan).not.toHaveBeenCalled();
  });

  it("a nudge says so on each axis", async () => {
    open();
    await nudgeNode("bar", 1, 0);
    expect(canvasAlert.value).toMatchObject({ message: "This layer stretches left to right. Change its constraint to move it sideways.", kind: "note" });
    showAlert("canvas", null);
    await nudgeNode("tall", 0, 10);
    expect(canvasAlert.value).toMatchObject({ message: "This layer stretches top to bottom. Change its constraint to move it up or down.", kind: "note" });
    expect(sendPlan).not.toHaveBeenCalled();
  });

  it("a nudge along the free axis still goes through", async () => {
    open();
    await nudgeNode("bar", 1, 10);
    expect(sendPlan).toHaveBeenCalledTimes(1);
    expect(written(plan()(view()))).toEqual({ "position.y": 110 });
  });
});

describe("a placed layer that fills its frame from one edge", () => {
  const FILL_X = "This layer fills the width. Give it a fixed width to move it sideways.";

  it("a sideways drag tells the person, previews no move and writes nothing", () => {
    open();
    const { picker } = controller();
    picker.down(pointer(200, 460), at(200, 460));
    picker.move(pointer(240, 460), at(240, 460));
    flush();
    expect(canvasAlert.value).toMatchObject({ message: FILL_X, kind: "note" });
    expect(preview).not.toHaveBeenCalled();
    picker.up(pointer(240, 460), at(240, 460));
    expect(sendPlan).not.toHaveBeenCalled();
  });

  it("a diagonal drag writes only the vertical position", () => {
    open();
    const { picker } = controller();
    picker.down(pointer(200, 460), at(200, 460));
    picker.move(pointer(240, 475), at(240, 475));
    flush();
    picker.up(pointer(240, 475), at(240, 475));
    expect(sendPlan).toHaveBeenCalledTimes(1);
    expect(Object.keys(written(plan()(view())))).toEqual(["position.y"]);
  });

  it("a nudge along the filled axis says so and writes nothing", async () => {
    open();
    await nudgeNode("wide", 1, 0);
    expect(canvasAlert.value).toMatchObject({ message: FILL_X, kind: "note" });
    expect(sendPlan).not.toHaveBeenCalled();
    await nudgeNode("wide", 0, 1);
    expect(sendPlan).toHaveBeenCalledTimes(1);
    expect(written(plan()(view()))).toEqual({ "position.y": 11 });
  });

  it("a fill layer taken out of auto layout with Ctrl gets no such note, since its width is written", () => {
    open();
    const { picker } = controller();
    picker.down(pointer(200, 20), at(200, 20));
    picker.move(pointer(240, 30, { ctrlKey: true }), at(240, 30));
    flush();
    expect(canvasAlert.value).toBeNull();
    picker.up(pointer(240, 30, { ctrlKey: true }), at(240, 30));
    expect(sendPlan).toHaveBeenCalledTimes(1);
    expect(written(plan()(view()))["size.w"]).toBe(400);
  });
});

describe("pointer work is done once per frame", () => {
  it("ten move events in one frame cause one plan evaluation", () => {
    open();
    const { picker } = controller();
    picker.down(pointer(30, 230), at(30, 230));
    for (let step = 1; step <= 10; step += 1) picker.move(pointer(30 + step * 4, 230), at(30 + step * 4, 230));
    expect(preview).not.toHaveBeenCalled();
    flush();
    expect(preview).toHaveBeenCalledTimes(1);
  });

  it("ten resize events in one frame cause one plan evaluation", () => {
    open("dot");
    const { picker } = controller();
    picker.beginResize("se", { x: 60, y: 260 });
    for (let step = 1; step <= 10; step += 1) picker.moveResize(pointer(60 + step, 260), { x: 60 + step, y: 260 });
    flush();
    expect(preview).toHaveBeenCalledTimes(1);
  });

  it("a release before the frame uses the last pointer position", () => {
    open();
    const { picker } = controller();
    picker.down(pointer(30, 230), at(30, 230));
    for (let step = 1; step <= 10; step += 1) picker.move(pointer(30 + step * 4, 230), at(30 + step * 4, 230));
    picker.up(pointer(70, 230), at(70, 230));
    expect(sendPlan).toHaveBeenCalledTimes(1);
    expect(written(plan()(view()))).toEqual({ "position.x": 60 });
  });
});

describe("an instance is dragged by its content", () => {
  it("a press and a drag on its label moves the instance", () => {
    open();
    const { picker, onSelect } = controller();
    picker.down(pointer(200, 400), at(200, 400));
    expect(onSelect).toHaveBeenLastCalledWith("submit.label");
    picker.move(pointer(200, 300), at(200, 300));
    flush();
    picker.up(pointer(200, 300), at(200, 300));
    expect(onSelect).toHaveBeenLastCalledWith("submit");
    expect(canvasAlert.value).toBeNull();
    expect(sendPlan).toHaveBeenCalledTimes(1);
    const outcome = plan()(view());
    expect("batch" in outcome && outcome.batch[0]).toMatchObject({ op: "node.mv", id: "submit" });
  });

  it("a press without a drag still selects the child", () => {
    open();
    const { picker, onSelect } = controller();
    picker.down(pointer(200, 400), at(200, 400));
    picker.up(pointer(200, 400), at(200, 400));
    expect(onSelect).toHaveBeenLastCalledWith("submit.label");
    expect(sendPlan).not.toHaveBeenCalled();
  });
});

describe("insert goes through the route", () => {
  it("places an icon and an image where a route allows add", async () => {
    const stop = registerEditRoute({
      claims: (target) => target.state === "error",
      node: (v, target) => v.node(target.screen, target.node),
      plan: () => ({ batch: [], label: "x" }),
      actions: ["add"],
      action: (_v, target, action, label) => ({ batch: [{ op: "state.add", screen: target.screen, state: "error", action }] as never, label }),
    });
    selection.value = { screen: "login", state: "error", mode: null, device: null, node: "list" };
    open();
    selection.value = { screen: "login", state: "error", mode: null, device: null, node: "list" };
    await insertIcon("search");
    await insertImage();
    expect(sendPlan).toHaveBeenCalledTimes(2);
    expect(canvasAlert.value).toBeNull();
    stop();
  });
});
