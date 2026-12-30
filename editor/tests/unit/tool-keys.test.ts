import { afterEach, describe, expect, it, vi } from "vitest";
import { handleToolKey, type KeyActions } from "../../src/tools/keys";

function actions(selected = true): KeyActions & { calls: string[] } {
  const calls: string[] = [];
  return {
    calls,
    tool: (tool) => void calls.push(`tool:${tool}`),
    toggleFrame: () => void calls.push("frame"),
    remove: () => void calls.push("remove"),
    duplicate: () => void calls.push("duplicate"),
    nudge: (dx, dy) => void calls.push(`nudge:${dx},${dy}`),
    escape: () => {
      calls.push("escape");
      return true;
    },
    hasSelection: () => selected,
  };
}

function press(key: string, init: KeyboardEventInit = {}, target: EventTarget = document.body): KeyboardEvent {
  const event = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...init });
  Object.defineProperty(event, "target", { value: target });
  return event;
}

afterEach(() => {
  document.body.innerHTML = "";
});

describe("tool keys", () => {
  it("switches tools with V F R O T I", () => {
    const set = actions();
    for (const key of ["v", "f", "r", "o", "t", "i"]) expect(handleToolKey(press(key), set)).toBe(true);
    expect(set.calls).toEqual(["tool:select", "tool:frame", "tool:rect", "tool:ellipse", "tool:text", "tool:instance"]);
  });

  it("toggles the device frame with Shift+F and not with F", () => {
    const set = actions();
    expect(handleToolKey(press("F", { shiftKey: true }), set)).toBe(true);
    expect(set.calls).toEqual(["frame"]);
    expect(handleToolKey(press("f"), set)).toBe(true);
    expect(set.calls).toEqual(["frame", "tool:frame"]);
  });

  it("deletes, duplicates and nudges the selection", () => {
    const set = actions();
    expect(handleToolKey(press("Delete"), set)).toBe(true);
    expect(handleToolKey(press("Backspace"), set)).toBe(true);
    const duplicate = press("d", { ctrlKey: true });
    expect(handleToolKey(duplicate, set)).toBe(true);
    expect(duplicate.defaultPrevented).toBe(true);
    expect(handleToolKey(press("d", { metaKey: true }), set)).toBe(true);
    expect(handleToolKey(press("ArrowLeft"), set)).toBe(true);
    expect(handleToolKey(press("ArrowDown", { shiftKey: true }), set)).toBe(true);
    expect(set.calls).toEqual(["remove", "remove", "duplicate", "duplicate", "nudge:-1,0", "nudge:0,8"]);
  });

  it("keeps nudging while an arrow is held and repeats nothing else", () => {
    const set = actions();
    expect(handleToolKey(press("ArrowRight", { repeat: true }), set)).toBe(true);
    expect(handleToolKey(press("Delete", { repeat: true }), set)).toBe(false);
    expect(handleToolKey(press("d", { ctrlKey: true, repeat: true }), set)).toBe(false);
    expect(set.calls).toEqual(["nudge:1,0"]);
  });

  it("does nothing to a selection that is not there", () => {
    const set = actions(false);
    expect(handleToolKey(press("Delete"), set)).toBe(false);
    expect(handleToolKey(press("ArrowUp"), set)).toBe(false);
    expect(handleToolKey(press("d", { ctrlKey: true }), set)).toBe(false);
    expect(set.calls).toEqual([]);
  });

  it("ignores typing targets, repeats, prevented events and modifiers", () => {
    const set = actions();
    const input = document.createElement("input");
    document.body.appendChild(input);
    expect(handleToolKey(press("v", {}, input), set)).toBe(false);
    expect(handleToolKey(press("Delete", {}, input), set)).toBe(false);
    expect(handleToolKey(press("v", { repeat: true }), set)).toBe(false);
    expect(handleToolKey(press("v", { altKey: true }), set)).toBe(false);
    expect(handleToolKey(press("v", { ctrlKey: true }), set)).toBe(false);
    const prevented = press("Delete");
    prevented.preventDefault();
    expect(handleToolKey(prevented, set)).toBe(false);
    expect(set.calls).toEqual([]);
  });

  it("ignores keys while a dialog or menu is open but not for the always-present screens list", () => {
    const set = actions();
    const screens = document.createElement("div");
    screens.setAttribute("role", "listbox");
    document.body.appendChild(screens);
    expect(handleToolKey(press("r"), set)).toBe(true);
    set.calls.length = 0;
    for (const role of ["dialog", "menu"]) {
      const open = document.createElement("div");
      open.setAttribute("role", role);
      document.body.appendChild(open);
      expect(handleToolKey(press("r"), set)).toBe(false);
      expect(handleToolKey(press("Delete"), set)).toBe(false);
      open.remove();
    }
    expect(set.calls).toEqual([]);
  });

  it("leaves Ctrl+Z, Ctrl+Y, Ctrl+Shift+Z and Ctrl+K alone", () => {
    const set = actions();
    for (const init of [
      { key: "z", ctrlKey: true },
      { key: "z", metaKey: true },
      { key: "y", ctrlKey: true },
      { key: "z", ctrlKey: true, shiftKey: true },
      { key: "k", ctrlKey: true },
    ]) {
      const event = press(init.key, init);
      expect(handleToolKey(event, set)).toBe(false);
      expect(event.defaultPrevented).toBe(false);
    }
    expect(set.calls).toEqual([]);
  });

  it("does not nudge or delete when focus is in another panel", () => {
    const set = actions();
    const button = document.createElement("button");
    document.body.appendChild(button);
    expect(handleToolKey(press("Delete", {}, button), set)).toBe(false);
    expect(handleToolKey(press("ArrowRight", {}, button), set)).toBe(false);
    const viewport = document.createElement("div");
    viewport.className = "canvas-viewport";
    const inside = document.createElement("button");
    viewport.appendChild(inside);
    document.body.appendChild(viewport);
    expect(handleToolKey(press("ArrowRight", {}, inside), set)).toBe(true);
    expect(set.calls).toEqual(["nudge:1,0"]);
  });

  it("uses Escape only when something was cancelled", () => {
    const quiet: KeyActions = { ...actions(), escape: vi.fn(() => false) };
    const event = press("Escape");
    expect(handleToolKey(event, quiet)).toBe(false);
    expect(event.defaultPrevented).toBe(false);
    const busy = actions();
    expect(handleToolKey(press("Escape"), busy)).toBe(true);
  });

  it("cancels while the key of a free move is still held", () => {
    for (const held of [{ ctrlKey: true }, { metaKey: true }]) {
      const busy = actions();
      expect(handleToolKey(press("Escape", held), busy)).toBe(true);
      expect(busy.calls).toEqual(["escape"]);
    }
  });
});
