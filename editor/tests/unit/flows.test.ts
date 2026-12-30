import { describe, expect, it } from "vitest";
import {
  applyLink,
  arrowOrigin,
  CARD_MAX,
  cardSize,
  flowLayout,
  initialPreview,
  nextScreen,
  overlayRect,
  parseFlows,
  popPreview,
  previewStart,
  refOf,
  stateOf,
  syncPreview,
  type FlowLink,
} from "../../src/panels/flows-model";
import { labelPoint } from "../../src/panels/Flows";

const link = (patch: Partial<FlowLink>): FlowLink => ({ from: "a/x", on: "tap", action: "navigate", ...patch });

describe("flow layout", () => {
  it("flow_layout_is_bfs_columns", () => {
    const flows = parseFlows({
      start: "login",
      links: [
        { from: "login/submit", on: "tap", action: "navigate", to: "home" },
        { from: "login/help", on: "long-press", action: "navigate", to: "faq" },
        { from: "home/menu", on: "tap", action: "overlay", to: "sheet" },
        { from: "home/back", on: "tap", action: "back" },
        { from: "sheet/close", on: "tap", action: "navigate", to: "login" },
      ],
    });
    expect(flowLayout(["faq", "home", "login", "orphan", "sheet"], flows)).toEqual([["login"], ["home", "faq"], ["sheet"], ["orphan"]]);
  });

  it("falls back to the first screen without a start and skips a last column when everything is reached", () => {
    expect(flowLayout(["b", "a"], parseFlows({ links: [{ from: "a/x", on: "tap", action: "navigate", to: "b" }] }))).toEqual([["a"], ["b"]]);
    expect(flowLayout([], parseFlows(null))).toEqual([]);
  });

  it("ignores links to unknown screens and bad data", () => {
    const flows = parseFlows({ start: "a", links: [{ from: "a/x", on: "tap", action: "navigate", to: "ghost" }, { nonsense: true }] });
    expect(flows.links).toHaveLength(1);
    expect(flowLayout(["a"], flows)).toEqual([["a"]]);
  });
});

describe("preview start", () => {
  const screens = ["b", "a", "c"];

  it("is the start screen when one is set", () => {
    expect(previewStart(screens, parseFlows({ start: "c", links: [] }), "b")).toBe("c");
  });

  it("is the selected screen when no start is set or the start is gone", () => {
    expect(previewStart(screens, parseFlows(null), "b")).toBe("b");
    expect(previewStart(screens, parseFlows({ start: "ghost", links: [] }), "b")).toBe("b");
  });

  it("is the first screen when nothing is selected, and null with no screens", () => {
    expect(previewStart(screens, parseFlows(null), null)).toBe("a");
    expect(previewStart(screens, parseFlows(null), "ghost")).toBe("a");
    expect(previewStart([], parseFlows(null), "b")).toBeNull();
  });
});

describe("flow card size", () => {
  it("keeps the shape of the device inside the largest card", () => {
    const phone = cardSize({ width: 412, height: 915 });
    const desktop = cardSize({ width: 1440, height: 900 });
    expect(phone.w / phone.h).toBeCloseTo(412 / 915, 6);
    expect(desktop.w / desktop.h).toBeCloseTo(1.6, 6);
    for (const size of [phone, desktop]) {
      expect(size.w).toBeLessThanOrEqual(CARD_MAX.w);
      expect(size.h).toBeLessThanOrEqual(CARD_MAX.h);
      expect(size.scale).toBeLessThanOrEqual(1);
    }
    expect(cardSize({ width: 100, height: 50 })).toEqual({ w: 100, h: 50, scale: 1 });
  });
});

describe("arrow origin", () => {
  it("is the middle of the node, held inside the screen when the node is scrolled out of it", () => {
    const screen = { width: 400, height: 800 };
    expect(arrowOrigin([100, 200, 50, 20], screen)).toEqual({ x: 125, y: 210 });
    expect(arrowOrigin([100, 1900, 50, 20], screen)).toEqual({ x: 125, y: 800 });
    expect(arrowOrigin([-300, 200, 50, 20], screen)).toEqual({ x: 0, y: 210 });
    expect(arrowOrigin(undefined, screen)).toEqual({ x: 200, y: 400 });
  });
});

describe("next_screen", () => {
  it("navigate pushes the target", () => {
    expect(nextScreen(["login"], link({ action: "navigate", to: "home" }))).toEqual(["login", "home"]);
  });

  it("back pops but never empties the history", () => {
    expect(nextScreen(["login", "home"], link({ action: "back" }))).toEqual(["login"]);
    expect(nextScreen(["login"], link({ action: "back" }))).toEqual(["login"]);
  });

  it("overlay, close-overlay, open-url and set-state leave the history alone", () => {
    for (const action of ["overlay", "close-overlay", "open-url", "set-state"] as const) {
      expect(nextScreen(["a", "b"], link({ action, to: "c", url: "u", state: "s" }))).toEqual(["a", "b"]);
    }
  });

  it("navigate without a target is a no-op", () => {
    expect(nextScreen(["a"], link({ action: "navigate" }))).toEqual(["a"]);
  });
});

describe("applyLink", () => {
  const start = initialPreview("login");

  it("navigates, resets the state and clears overlays", () => {
    const state = applyLink({ ...start, states: { login: "error", home: "x" }, overlays: [{ screen: "sheet", position: "center" }] }, link({ to: "home" }));
    expect(state.history).toEqual(["login", "home"]);
    expect(state.states).toEqual({ login: "error" });
    expect(state.overlays).toEqual([]);
  });

  it("back pops an overlay first, then the history", () => {
    const withOverlay = applyLink({ ...start, history: ["login", "home"] }, link({ action: "overlay", to: "sheet", position: "bottom" }));
    expect(withOverlay.overlays).toEqual([{ screen: "sheet", position: "bottom" }]);
    const closed = applyLink(withOverlay, link({ action: "back" }));
    expect(closed.overlays).toEqual([]);
    expect(closed.history).toEqual(["login", "home"]);
    expect(applyLink(closed, link({ action: "back" })).history).toEqual(["login"]);
  });

  it("overlay defaults to the centre and close-overlay pops the top one", () => {
    const first = applyLink(start, link({ action: "overlay", to: "a" }));
    const second = applyLink(first, link({ action: "overlay", to: "b", position: "top" }));
    expect(second.overlays.map((entry) => entry.position)).toEqual(["center", "top"]);
    expect(applyLink(second, link({ action: "close-overlay" })).overlays).toEqual([{ screen: "a", position: "center" }]);
  });

  it("set-state switches the state and open-url only shows a toast", () => {
    expect(stateOf(applyLink(start, link({ from: "login/x", action: "set-state", state: "busy" })), "login")).toBe("busy");
    const toast = applyLink(start, link({ action: "open-url", url: "https://example.com" }));
    expect(toast.toast).toBe("https://example.com");
    expect(toast.history).toEqual(["login"]);
  });

  it("set-state on an overlay changes the overlay and leaves the base unchanged", () => {
    const open = applyLink(start, link({ action: "overlay", to: "sheet" }));
    const done = applyLink(open, link({ from: "sheet/save", action: "set-state", state: "done" }));
    expect(stateOf(done, "sheet")).toBe("done");
    expect(stateOf(done, "login")).toBeNull();
    expect(stateOf(applyLink(done, link({ action: "close-overlay" })), "login")).toBeNull();
    expect(stateOf(applyLink(done, link({ action: "overlay", to: "sheet" })), "sheet")).toBeNull();
  });

  it("navigate or overlay to a missing screen shows a message and keeps the history", () => {
    const known = ["login", "home"];
    const nav = applyLink(start, link({ to: "ghost" }), known);
    expect(nav.history).toEqual(["login"]);
    expect(nav.message).toContain("ghost");
    const over = applyLink(start, link({ action: "overlay", to: "ghost" }), known);
    expect(over.overlays).toEqual([]);
    expect(over.message).toContain("ghost");
    expect(applyLink(nav, link({ to: "home" }), known).message).toBeNull();
  });

  it("syncPreview drops missing screens and falls back to the start", () => {
    const deep = applyLink(applyLink(start, link({ to: "home" })), link({ action: "overlay", to: "sheet" }));
    expect(syncPreview(deep, ["login", "home", "sheet"], "login")).toBe(deep);
    expect(syncPreview(deep, ["login", "home"], "login").overlays).toEqual([]);
    const reset = syncPreview(deep, ["login"], "login");
    expect(reset.history).toEqual(["login"]);
    expect(reset.message).toContain("home");
    expect(syncPreview(deep, ["login", "home"], "login").history).toEqual(["login", "home"]);
  });

  it("popPreview mirrors the back link", () => {
    const moved = applyLink(start, link({ to: "home" }));
    expect(popPreview(moved).history).toEqual(["login"]);
    expect(popPreview(start)).toEqual(start);
  });
});

describe("overlayRect", () => {
  it("places the overlay at its position inside the base screen", () => {
    const base = { w: 400, h: 800 };
    const sheet = { w: 400, h: 300 };
    expect(overlayRect("bottom", base, sheet, 10)).toEqual({ left: 10, top: 510, width: 400, height: 300 });
    expect(overlayRect("top", base, sheet, 0)).toEqual({ left: 0, top: 0, width: 400, height: 300 });
    expect(overlayRect("center", base, { w: 200, h: 200 }, 0)).toEqual({ left: 100, top: 300, width: 200, height: 200 });
  });
});

describe("flow labels", () => {
  it("a label sits between the edge of its card and the arrow's end", () => {
    const card = { id: "a", x: 0, y: 0, w: 100, h: 200 };
    expect(labelPoint(card, { x: 50, y: 100 }, { x: 200, y: 100 })).toEqual({ x: 150, y: 100 });
    expect(labelPoint({ ...card, x: 300 }, { x: 350, y: 100 }, { x: 200, y: 100 })).toEqual({ x: 250, y: 100 });
    expect(labelPoint(card, { x: 50, y: 150 }, { x: 50, y: 300 })).toEqual({ x: 50, y: 250 });
  });
});

describe("links that name a state", () => {
  const screens = ["home", "detail"];

  it("reads a screen with and without a state", () => {
    expect(refOf("home")).toEqual({ screen: "home", state: null });
    expect(refOf("home@empty")).toEqual({ screen: "home", state: "empty" });
    expect(refOf("home@")).toEqual({ screen: "home", state: null });
  });

  it("places the target screen beside its source and starts at the named state", () => {
    const flows = parseFlows({ start: "home@empty", links: [{ from: "home/x", on: "tap", action: "navigate", to: "detail@error" }] });
    expect(flowLayout(screens, flows)).toEqual([["home"], ["detail"]]);
    const start = previewStart(screens, flows, null) as string;
    expect(start).toBe("home@empty");
    expect(initialPreview(start)).toMatchObject({ history: ["home"], states: { home: "empty" } });
  });

  it("opens a screen and an overlay in the named state", () => {
    const opened = applyLink(initialPreview("home"), link({ to: "detail@error" }), screens);
    expect(opened).toMatchObject({ history: ["home", "detail"], states: { detail: "error" }, message: null });
    const over = applyLink(initialPreview("home"), link({ action: "overlay", to: "detail@error" }), screens);
    expect(over).toMatchObject({ overlays: [{ screen: "detail" }], states: { detail: "error" } });
    expect(applyLink(initialPreview("home"), link({ to: "ghost@x" }), screens).message).toContain("does not exist");
  });

  it("goes back to the state the same screen had before", () => {
    const first = initialPreview("home@empty");
    const full = applyLink(first, link({ to: "home@full" }), screens);
    expect(stateOf(full, "home")).toBe("full");
    const detail = applyLink(full, link({ to: "detail" }), screens);
    const back = popPreview(detail);
    expect(stateOf(back, "home")).toBe("full");
    expect(stateOf(popPreview(back), "home")).toBe("empty");
  });
});
