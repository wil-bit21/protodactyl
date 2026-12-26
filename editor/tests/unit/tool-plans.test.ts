import { describe, expect, it } from "vitest";
import type { EditTarget } from "../../src/edit-target";
import type { Plan, PlanOutcome, View } from "../../src/ops";
import { CHANGED_BY_ANOTHER } from "../../src/refusal";
import { EDIT_THE_COMPONENT } from "../../src/tools/drop";
import {
  planAddIcon,
  planAddImage,
  planAddInstance,
  planAddText,
  planDelete,
  planDraw,
  planDuplicate,
  planInsertSnippet,
  planMove,
  planNudge,
  planPropText,
  planRename,
  planResize,
  planSetId,
  planVisible,
} from "../../src/tools/plans";

type Raw = Record<string, any>;

function screenOf(rootChildren: Raw[]): Raw {
  return {
    id: "login",
    root: { id: "root", type: "frame", layout: { mode: "column" }, children: rootChildren },
  };
}

const title = { id: "title", type: "text", text: "Welcome" };
const email = { id: "email", type: "instance", component: "text-field", props: { label: "Email" } };
const card = { id: "card", type: "frame", layout: { mode: "none" }, size: { w: 200, h: 100 }, children: [{ id: "inner", type: "frame" }] };
const submit = { id: "submit", type: "instance", component: "button", props: { label: "Sign in" } };

const buttonComponent = {
  id: "button",
  base: {
    id: "button",
    type: "frame",
    children: [
      { id: "label", type: "text", text: "{props.label}" },
      { id: "hint", type: "text", text: "Static" },
    ],
  },
};

function viewOf(screen: Raw, files: Record<string, unknown> = {}): View {
  const find = (node: Raw, id: string): Raw | null => {
    if (node.id === id) return node;
    for (const child of node.children ?? []) {
      const found = find(child, id);
      if (found) return found;
    }
    return null;
  };
  return {
    file: (path) => (path === "screens/login.json" ? screen : (files[path] ?? null)),
    node: (_screen, id) => find(screen.root, id),
  };
}

const T = (node: string, state: string | null = null): EditTarget => ({ screen: "login", node, state });

function run(plan: Plan, view: View): PlanOutcome {
  return plan(view);
}

function batchOf(outcome: PlanOutcome) {
  if ("refused" in outcome) throw new Error(`refused: ${outcome.refused}`);
  return outcome.batch;
}

const base = () => viewOf(screenOf([title, email, card, submit]), { "components/button.json": buttonComponent });

describe("move and re-parent plans", () => {
  it("reorders by index and takes the index from the view, not from the panel", () => {
    const plan = planMove(T("title"), { id: "title", parent: "root", anchor: { before: "submit" } });
    expect(run(plan, base())).toEqual({ batch: [{ op: "node.mv", screen: "login", id: "title", parent: "root", index: 2 }], label: "move title" });
    const agentInserted = viewOf(screenOf([{ id: "new", type: "frame" }, title, email, card, submit]));
    expect(batchOf(run(plan, agentInserted))).toEqual([{ op: "node.mv", screen: "login", id: "title", parent: "root", index: 3 }]);
  });

  it("sends nothing when the drop lands on the same index", () => {
    expect(run(planMove(T("title"), { id: "title", parent: "root", anchor: { before: "email" } }), base())).toEqual({ batch: [], label: "move title" });
    expect(run(planMove(T("submit"), { id: "submit", parent: "root", anchor: { end: true } }), base())).toEqual({ batch: [], label: "move submit" });
  });

  it("appends without an index for an end anchor", () => {
    expect(batchOf(run(planMove(T("title"), { id: "title", parent: "root", anchor: { end: true } }), base()))).toEqual([
      { op: "node.mv", screen: "login", id: "title", parent: "root" },
    ]);
  });

  it("is one node.mv plus one node.set, with one label, when the parent and the position change", () => {
    const plan = planMove(T("title"), { id: "title", parent: "card", anchor: null, place: { from: [0, 0, 50, 20], to: { x: 10, y: 20 }, parent: [200, 100], fromParent: [400, 600] } });
    expect(run(plan, base())).toEqual({
      batch: [
        { op: "node.mv", screen: "login", id: "title", parent: "card" },
        { op: "node.set", screen: "login", id: "title", set: { position: { x: 10, y: 20, absolute: true } } },
      ],
      label: "move title into card",
    });
  });

  it("writes the narrow position keys when the node already has a position", () => {
    const placed = viewOf(screenOf([{ ...title, position: { x: 1, y: 2, absolute: true } }, card]));
    expect(batchOf(run(planMove(T("title"), { id: "title", parent: "root", anchor: null, place: { from: [1, 2, 50, 20], to: { x: 10, y: 2 }, parent: [400, 600], fromParent: [400, 600] } }), placed))).toEqual([
      { op: "node.set", screen: "login", id: "title", set: { "position.x": 10 } },
    ]);
    const unplaced = viewOf(screenOf([{ ...title, position: { x: 1, y: 2 } }, card]));
    expect(batchOf(run(planMove(T("title"), { id: "title", parent: "root", anchor: null, place: { from: [1, 2, 50, 20], to: { x: 1, y: 2 }, parent: [400, 600], fromParent: [400, 600] } }), unplaced))).toEqual([
      { op: "node.set", screen: "login", id: "title", set: { "position.absolute": true } },
    ]);
  });

  it("refuses when the target parent is gone, and when the node moved meanwhile", () => {
    const plan = planMove(T("title"), { id: "title", parent: "card", anchor: null });
    expect(run(plan, viewOf(screenOf([title, email]))).hasOwnProperty("refused")).toBe(true);
    expect(run(plan, viewOf(screenOf([title, email]))) as object).toMatchObject({ refused: CHANGED_BY_ANOTHER });
    const later = planMove(T("title"), { id: "title", parent: "root", anchor: { end: true } });
    expect(batchOf(run(later, base()))).toHaveLength(1);
    const moved = viewOf(screenOf([email, { ...card, children: [title] }, submit]));
    expect(run(later, moved)).toMatchObject({ refused: CHANGED_BY_ANOTHER });
  });

  it("refuses a drop into its own descendant, into an instance and a missing anchor", () => {
    expect(run(planMove(T("card"), { id: "card", parent: "inner", anchor: null }), base())).toMatchObject({
      refused: 'cannot move "card" into itself or one of its descendants',
    });
    const intoInstance = run(planMove(T("title"), { id: "title", parent: "submit", anchor: null }), base());
    expect(intoInstance).toMatchObject({ refused: expect.stringContaining(EDIT_THE_COMPONENT) });
    expect(run(planMove(T("title"), { id: "title", parent: "root", anchor: { before: "gone" } }), base())).toMatchObject({ refused: CHANGED_BY_ANOTHER });
  });
});

describe("draw and add plans", () => {
  it("draws into a none frame as an absolute node with the next free id", () => {
    const plan = planDraw(T("card"), { type: "rect", parent: "card", box: { x: 5, y: 6, w: 50, h: 40 } });
    expect(run(plan, base())).toEqual({
      batch: [
        {
          op: "node.add",
          screen: "login",
          parent: "card",
          node: { id: "rect-1", type: "rect", size: { w: 50, h: 40 }, position: { x: 5, y: 6, absolute: true }, fill: "#D9D9D9" },
        },
      ],
      label: "draw rect-1",
    });
    const taken = viewOf(screenOf([{ ...card, children: [{ id: "rect-1", type: "rect" }] }]));
    expect(batchOf(run(plan, taken))[0]).toMatchObject({ node: { id: "rect-2" } });
  });

  it("appends in auto layout without a position or an index", () => {
    const plan = planDraw(T("root"), { type: "ellipse", parent: "root", box: { x: 5, y: 6, w: 50, h: 40 } });
    expect(run(plan, base())).toEqual({
      batch: [{ op: "node.add", screen: "login", parent: "root", node: { id: "ellipse-1", type: "ellipse", size: { w: 50, h: 40 }, fill: "#D9D9D9" } }],
      label: "draw ellipse-1",
    });
  });

  it("refuses when the parent is gone or is an instance", () => {
    const plan = planDraw(T("card"), { type: "frame", parent: "card", box: { x: 0, y: 0, w: 10, h: 10 } });
    expect(run(plan, viewOf(screenOf([title])))).toMatchObject({ refused: CHANGED_BY_ANOTHER });
    const inside = planDraw(T("submit"), { type: "frame", parent: "submit", box: { x: 0, y: 0, w: 10, h: 10 } });
    expect(run(inside, base())).toMatchObject({ refused: expect.stringContaining(EDIT_THE_COMPONENT) });
  });

  it("creates a text node only with its first text", () => {
    const plan = planAddText(T("root"), { parent: "root", at: { x: 1, y: 2 }, text: "Hello" });
    expect(run(plan, base())).toEqual({
      batch: [{ op: "node.add", screen: "login", parent: "root", node: { id: "text-1", type: "text", text: "Hello" } }],
      label: "add text-1",
    });
    const free = planAddText(T("card"), { parent: "card", at: { x: 1, y: 2 }, text: "Hello" });
    expect(batchOf(run(free, base()))[0]).toMatchObject({ node: { id: "text-1", position: { x: 1, y: 2, absolute: true } } });
  });

  it("places an instance named after its component", () => {
    const plan = planAddInstance(T("root"), { parent: "root", at: { x: 0, y: 0 }, component: "button" });
    expect(run(plan, base())).toEqual({
      batch: [{ op: "node.add", screen: "login", parent: "root", node: { id: "button-1", type: "instance", component: "button" } }],
      label: "place button-1",
    });
  });

  it("adds an icon and an image placeholder", () => {
    expect(run(planAddIcon(T("root"), { parent: "root", name: "house" }), base())).toEqual({
      batch: [{ op: "node.add", screen: "login", parent: "root", node: { id: "icon-1", type: "icon", src: "house", size: { w: 24, h: 24 } } }],
      label: "add icon-1",
    });
    expect(run(planAddImage(T("root"), { parent: "root" }), base())).toEqual({
      batch: [
        { op: "node.add", screen: "login", parent: "root", node: { id: "image-1", type: "image", src: "placeholder:image-1", size: { w: "fill", h: 200 } } },
      ],
      label: "add image-1",
    });
  });

  it("inserts a snippet under a free id", () => {
    const plan = planInsertSnippet(T("root"), { parent: "root", snippet: "app-bar", params: { title: "Home" } });
    expect(run(plan, base())).toEqual({
      batch: [{ op: "snippet.insert", screen: "login", parent: "root", snippet: "app-bar", id: "app-bar-1", params: { title: "Home" } }],
      label: "insert app-bar-1",
    });
    expect(batchOf(run(planInsertSnippet(T("root"), { parent: "root", snippet: "app-bar" }), base()))[0]).not.toHaveProperty("params");
  });
});

describe("delete, duplicate and field plans", () => {
  it("deletes, and cascades only when asked", () => {
    expect(run(planDelete(T("submit"), { cascade: false }), base())).toEqual({ batch: [{ op: "node.rm", screen: "login", id: "submit" }], label: "delete submit" });
    expect(batchOf(run(planDelete(T("submit"), { cascade: true }), base()))).toEqual([{ op: "node.rm", screen: "login", id: "submit", cascade: true }]);
    expect(run(planDelete(T("gone"), { cascade: false }), base())).toMatchObject({ refused: CHANGED_BY_ANOTHER });
    expect(run(planDelete(T("root"), { cascade: false }), base())).toMatchObject({ refused: expect.any(String) });
  });

  it("duplicates under the next free copy id, computed from the view", () => {
    const plan = planDuplicate(T("email"));
    expect(run(plan, base())).toEqual({ batch: [{ op: "node.dup", screen: "login", id: "email", newId: "email-copy" }], label: "duplicate email" });
    const once = viewOf(screenOf([title, email, { ...email, id: "email-copy" }, card, submit]));
    expect(batchOf(run(plan, once))).toEqual([{ op: "node.dup", screen: "login", id: "email", newId: "email-copy-2" }]);
  });

  it("puts the copy of a freely placed layer beside it, and the next copy beside that one", () => {
    const dot = { id: "dot", type: "rect", size: { w: 40, h: 40 }, position: { x: 20, y: 30 } };
    const inFree = (...children: Raw[]) => viewOf(screenOf([{ id: "board", type: "frame", layout: { mode: "none" }, children }]));
    const dup = (view: View) => batchOf(run(planDuplicate(T("dot")), view));
    const put = (id: string, x: number, y: number) => [
      { op: "node.dup", screen: "login", id: "dot", newId: id },
      { op: "node.set", screen: "login", id, set: { "position.x": x, "position.y": y } },
    ];
    expect(dup(inFree(dot))).toEqual(put("dot-copy", 28, 38));
    expect(dup(inFree(dot, { ...dot, id: "dot-copy", position: { x: 28, y: 38 } }))).toEqual(put("dot-copy-2", 36, 46));
    const bare = { id: "dot", type: "rect" };
    expect(dup(inFree(bare))[1]).toEqual({ op: "node.set", screen: "login", id: "dot-copy", set: { position: { x: 8, y: 8 } } });
    const pinned = { ...dot, constraints: { h: "left-right", v: "top" } };
    expect(dup(inFree(pinned))[0]).toEqual({ op: "node.dup", screen: "login", id: "dot", newId: "dot-copy" });
    expect(dup(viewOf(screenOf([{ ...dot, position: { x: 20, y: 30, absolute: true } }])))).toEqual(put("dot-copy", 28, 38));
  });

  it("renames, changes the id, hides and shows", () => {
    expect(run(planRename(T("title"), "Heading"), base())).toEqual({
      batch: [{ op: "node.set", screen: "login", id: "title", set: { name: "Heading" } }],
      label: "rename title",
    });
    expect(run(planRename(T("title"), ""), viewOf(screenOf([{ ...title, name: "Heading" }])))).toEqual({
      batch: [{ op: "node.unset", screen: "login", id: "title", keys: ["name"] }],
      label: "rename title",
    });
    expect(run(planSetId(T("title"), "heading"), base())).toEqual({
      batch: [{ op: "node.set", screen: "login", id: "title", set: { id: "heading" } }],
      label: "change id of title",
    });
    expect(run(planVisible(T("title"), false), base())).toEqual({
      batch: [{ op: "node.set", screen: "login", id: "title", set: { visible: false } }],
      label: "hide title",
    });
    expect(run(planVisible(T("title"), true), viewOf(screenOf([{ ...title, visible: false }])))).toEqual({
      batch: [{ op: "node.unset", screen: "login", id: "title", keys: ["visible"] }],
      label: "show title",
    });
  });

  it("resizes with narrow keys and moves the origin for west and north handles", () => {
    expect(run(planResize(T("card"), { from: [0, 40, 200, 100], to: [0, 40, 120, 100], parent: [400, 600] }), base())).toEqual({
      batch: [{ op: "node.set", screen: "login", id: "card", set: { "size.w": 120 } }],
      label: "resize card",
    });
    expect(batchOf(run(planResize(T("title"), { from: [0, 0, 100, 20], to: [0, 0, 80, 30], parent: [400, 600] }), base()))).toEqual([
      { op: "node.set", screen: "login", id: "title", set: { size: { w: 80, h: 30 } } },
    ]);
    const placed = viewOf(screenOf([{ ...card, children: [{ id: "box", type: "rect", size: { w: 10, h: 10 }, position: { x: 5, y: 5, absolute: true } }] }]));
    expect(batchOf(run(planResize(T("box"), { from: [5, 5, 10, 10], to: [0, 5, 20, 10], parent: [200, 100] }), placed))).toEqual([
      { op: "node.set", screen: "login", id: "box", set: { "size.w": 20, "position.x": 0 } },
    ]);
  });

  it("nudges a placed node by narrow keys and writes the first position as one object", () => {
    const placed = viewOf(screenOf([{ ...card, children: [{ id: "box", type: "rect", position: { x: 5, y: 5, absolute: true } }] }]));
    expect(run(planNudge(T("box"), 1, 0), placed)).toEqual({
      batch: [{ op: "node.set", screen: "login", id: "box", set: { "position.x": 6 } }],
      label: "nudge box",
    });
    const fresh = viewOf(screenOf([{ ...card, children: [{ id: "box", type: "rect" }] }]));
    expect(batchOf(run(planNudge(T("box"), 0, -10), fresh))).toEqual([
      { op: "node.set", screen: "login", id: "box", set: { position: { x: 0, y: -10 } } },
    ]);
  });
});

describe("instance child text", () => {
  it("edits the bound prop on the instance", () => {
    expect(run(planPropText(T("submit.label"), "Go"), base())).toEqual({
      batch: [{ op: "node.set", screen: "login", id: "submit", set: { "props.label": "Go" } }],
      label: "edit label of submit",
    });
  });

  it("refuses a child that is not bound, with the sentence", () => {
    expect(run(planPropText(T("submit.hint"), "Go"), base())).toMatchObject({ refused: EDIT_THE_COMPONENT });
    expect(run(planPropText(T("submit.missing"), "Go"), base())).toMatchObject({ refused: EDIT_THE_COMPONENT });
  });

  it("refuses when the component changed so the text is no longer bound", () => {
    const plan = planPropText(T("submit.label"), "Go");
    expect(batchOf(run(plan, base()))).toHaveLength(1);
    const changed = viewOf(screenOf([title, email, card, submit]), {
      "components/button.json": { ...buttonComponent, base: { ...buttonComponent.base, children: [{ id: "label", type: "text", text: "Fixed" }] } },
    });
    expect(run(plan, changed)).toMatchObject({ refused: CHANGED_BY_ANOTHER });
  });

  it("refuses when the instance is gone", () => {
    const plan = planPropText(T("submit.label"), "Go");
    expect(batchOf(run(plan, base()))).toHaveLength(1);
    expect(run(plan, viewOf(screenOf([title])))).toMatchObject({ refused: CHANGED_BY_ANOTHER });
  });
});
