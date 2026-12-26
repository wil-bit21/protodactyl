import { describe, expect, it } from "vitest";
import { NOT_AVAILABLE_HERE, type EditTarget } from "../../src/edit-target";
import type { Plan, View } from "../../src/ops";
import { CHANGED_BY_ANOTHER } from "../../src/refusal";
import "../../src/state-target";
import { stateNodeOf } from "../../src/state-target";
import { planAddIcon, planAddImage, planAddText, planDelete, planDraw, planDuplicate, planNudge, planPropText, planResize, planSetId, planText, planVisible, RENAME_IN_BASE } from "../../src/tools/plans";

type Raw = Record<string, any>;

const button = { id: "button", base: { id: "button", type: "frame", children: [{ id: "label", type: "text", text: "{props.label}" }] } };

function screen(): Raw {
  return {
    id: "login",
    root: {
      id: "root",
      type: "frame",
      layout: { mode: "column" },
      children: [
        { id: "title", type: "text", text: "Welcome" },
        { id: "board", type: "frame", layout: { mode: "none" }, size: { w: 200, h: 200 }, children: [] },
      ],
    },
    states: {
      error: {
        overrides: [
          { op: "add", target: "board", node: { id: "rect-1", type: "rect", size: { w: 40, h: 40 }, position: { x: 10, y: 10 } } },
          { op: "add", target: "root", node: { id: "banner", type: "frame", layout: { mode: "column" }, children: [{ id: "text-1", type: "text", text: "Wrong password" }] } },
          { op: "add", target: "root", node: { id: "retry", type: "instance", component: "button", props: { label: "Try again" } } },
          { op: "remove", target: "title" },
        ],
      },
      busy: { overrides: [] },
    },
  };
}

function viewOf(file: Raw): View {
  return {
    file: (path) => (path === "screens/login.json" ? file : path === "components/button.json" ? button : null),
    node: (_screen, id) => stateNodeOf({ ...file, states: { none: { overrides: [] } } }, "none", id),
  };
}

const at = (node: string, state: string | null = "error"): EditTarget => ({ screen: "login", node, state });
const batch = (plan: Plan, file = screen()) => {
  const outcome = plan(viewOf(file));
  if ("refused" in outcome) throw new Error(outcome.refused);
  return outcome.batch;
};
const refusal = (plan: Plan, file = screen()) => {
  const outcome = plan(viewOf(file));
  return "refused" in outcome ? outcome.refused : null;
};
const override = (value: Raw) => [{ op: "state.override", screen: "login", state: "error", override: value }];

describe("canvas tools in a state", () => {
  it("adds into a frame that the state added", () => {
    expect(batch(planAddText(at("banner"), { parent: "banner", text: "Hello" }))).toEqual(override({ op: "add", target: "banner", node: { id: "text-2", type: "text", text: "Hello" } }));
  });

  it("draws, adds an icon and adds an image as add overrides", () => {
    const drawn = batch(planDraw(at("board"), { type: "rect", parent: "board", box: { x: 5, y: 6, w: 30, h: 20 } }));
    expect(drawn[0].override).toMatchObject({ op: "add", target: "board", node: { id: "rect-2", type: "rect", position: { x: 5, y: 6, absolute: true } } });
    expect(batch(planAddIcon(at("root"), { parent: "root", name: "check" }))[0].override).toMatchObject({ op: "add", target: "root", node: { id: "icon-1", src: "check" } });
    expect(batch(planAddImage(at("root"), { parent: "root" }))[0].override).toMatchObject({ op: "add", target: "root", node: { id: "image-1", type: "image" } });
  });

  it("counts the ids of every state when it names a new layer in the base or in another state", () => {
    expect(batch(planDraw(at("board", null), { type: "rect", parent: "board", box: { x: 0, y: 0, w: 9, h: 9 } }))[0]).toMatchObject({ op: "node.add", node: { id: "rect-2" } });
    expect(batch(planAddText(at("root", "busy"), { parent: "root", text: "x" }))[0].override).toMatchObject({ node: { id: "text-2" } });
  });

  it("deletes a base layer and a layer the state added", () => {
    expect(batch(planDelete(at("board"), { cascade: false }))).toEqual(override({ op: "remove", target: "board" }));
    expect(batch(planDelete(at("rect-1"), { cascade: false }))).toEqual(override({ op: "remove", target: "rect-1" }));
    expect(refusal(planDelete(at("title"), { cascade: false }))).toBe(CHANGED_BY_ANOTHER);
  });

  it("edits the text of a layer the state added, and of an instance the state added", () => {
    expect(batch(planText(at("text-1"), "Try again"))).toEqual(override({ target: "text-1", set: { text: "Try again" } }));
    expect(batch(planPropText(at("retry.label"), "Once more"))).toEqual(override({ target: "retry", set: { "props.label": "Once more" } }));
  });

  it("nudges and resizes a layer the state added", () => {
    expect(batch(planNudge(at("rect-1"), 10, 0))).toEqual(override({ target: "rect-1", set: { "position.x": 20 } }));
    const wider = planResize(at("rect-1"), { from: [10, 10, 40, 40], to: [10, 10, 60, 40], parent: [200, 200] });
    expect(batch(wider)).toEqual(override({ target: "rect-1", set: { "size.w": 60 } }));
  });

  describe("the eye", () => {
    const hiddenIn = (base: boolean, overrides: Raw[]): Raw => {
      const file = screen();
      if (base) file.root.children[0].visible = false;
      file.states.error.overrides = overrides;
      return file;
    };

    it("shows in the state a layer that the base hides", () => {
      expect(batch(planVisible(at("title"), true), hiddenIn(true, []))).toEqual(override({ target: "title", set: { visible: true } }));
      expect(batch(planVisible(at("title"), true), hiddenIn(true, [{ target: "title", set: { visible: false } }]))).toEqual(override({ target: "title", set: { visible: true } }));
    });

    it("takes the state's own hiding away when the base shows the layer", () => {
      const file = hiddenIn(false, [{ target: "title", set: { text: "Oops", visible: false } }]);
      expect(batch(planVisible(at("title"), true), file)).toEqual([{ op: "state.set", screen: "login", state: "error", overrides: [{ target: "title", set: { text: "Oops" } }] }]);
    });

    it("shows a layer that the state added hidden", () => {
      const file = hiddenIn(false, [{ op: "add", target: "root", node: { id: "extra", type: "text", text: "x", visible: false } }]);
      expect(batch(planVisible(at("extra"), true), file)).toEqual(override({ target: "extra", set: { visible: true } }));
    });

    it("writes nothing for a layer that is already as asked", () => {
      expect(batch(planVisible(at("title"), true), hiddenIn(false, []))).toEqual([]);
      expect(batch(planVisible(at("title"), false), hiddenIn(true, []))).toEqual([]);
    });
  });

  it("refuses to change an id in a state and says where it is done", () => {
    expect(refusal(planSetId(at("board"), "panel"))).toBe(RENAME_IN_BASE);
    expect(refusal(planSetId(at("rect-1"), "panel"))).toBe(RENAME_IN_BASE);
    expect(batch(planSetId(at("board", null), "panel"))).toEqual([{ op: "node.set", screen: "login", id: "board", set: { id: "panel" } }]);
  });

  it("says that duplicate is made on the base screen", () => {
    expect(refusal(planDuplicate(at("rect-1")))).toBe(NOT_AVAILABLE_HERE);
    expect(refusal(planDuplicate(at("board")))).toBe(NOT_AVAILABLE_HERE);
  });

  it("refuses when the state is gone", () => {
    const file = screen();
    delete file.states.error;
    expect(refusal(planAddText(at("root"), { parent: "root", text: "x" }), file)).toBe(CHANGED_BY_ANOTHER);
    expect(refusal(planDelete(at("board"), { cascade: false }), file)).toBe(CHANGED_BY_ANOTHER);
  });
});
