import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { h, render } from "preact";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { LayerRow } from "../../src/panels/LayerRow";
import { Layers, nodePathOf } from "../../src/panels/Layers";
import { closeMenu, ContextMenu } from "../../src/shell/ContextMenu";
import type { LayoutNode } from "../../src/panels/geometry";
import { currentLayout } from "../../src/panels/layout-state";
import { dropForRow, mergeHidden, zoneFor } from "../../src/panels/tree";
import { sendPlan, view, type Plan, type SendResult } from "../../src/ops";
import { project, resetStore, selection } from "../../src/store";
import { EDIT_THE_COMPONENT } from "../../src/tools/drop";
import { resetTools } from "../../src/tools/tool-state";

vi.mock("../../src/ops", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../src/ops")>();
  return { ...actual, sendPlan: vi.fn(), preview: vi.fn(), cancelPreview: vi.fn() };
});

type Raw = Record<string, any>;

const raw: Raw = {
  id: "login",
  root: {
    id: "root",
    type: "frame",
    layout: { mode: "column" },
    children: [
      { id: "title", type: "text", text: "Welcome" },
      { id: "card", name: "Card", type: "frame", layout: { mode: "column" }, children: [{ id: "note", type: "text", text: "Hi" }] },
      { id: "email", type: "instance", component: "text-field" },
      { id: "ghost", type: "text", text: "Boo", visible: false },
    ],
  },
};

function lay(id: string, children: LayoutNode[] = [], type = "frame"): LayoutNode {
  return { id, type, box: [0, 0, 10, 10], size: { w: 1, h: 1 }, resolved: {}, tokens: {}, children };
}

const tree = lay("root", [lay("title", [], "text"), lay("card", [lay("note", [], "text")]), lay("email", [lay("email.label", [], "text")])]);

let host: HTMLElement;
let frames = new Map<number, () => void>();
let frameId = 0;

function flushFrames(): void {
  const run = [...frames.values()];
  frames = new Map();
  for (const frame of run) frame();
}

const ok: SendResult = { ok: true, projectRev: "p", changed: [], fileRevs: {}, entry: null };

function sent(index = 0): Plan {
  return vi.mocked(sendPlan).mock.calls[index][0];
}

function batchOf(index = 0) {
  const outcome = sent(index)(view());
  if ("refused" in outcome) throw new Error(outcome.refused);
  return outcome;
}

const wait = (ms = 0) => new Promise((resolve) => setTimeout(resolve, ms));

function el<T extends HTMLElement = HTMLElement>(testid: string): T {
  const found = host.querySelector(`[data-testid="${testid}"]`);
  if (!found) throw new Error(`no ${testid}`);
  return found as T;
}

function mount(state: string | null = null) {
  project.value = {
    projectRev: "p1",
    manifest: {},
    tokens: {},
    screens: {},
    components: {},
    flows: null,
    files: { "screens/login.json": raw },
    reports: [],
    imports: [],
    skipped: { reports: 0, imports: 0 },
    fileRevs: {},
  };
  selection.value = { screen: "login", state, mode: null, device: null, node: null };
  currentLayout.value = { screen: "login", state, layout: { screen: "login", state, mode: "light", device: "d", width: 1, height: 1, root: tree } };
  render(h(Layers, {}), host);
}

beforeEach(() => {
  resetStore();
  resetTools();
  frames = new Map();
  vi.stubGlobal("requestAnimationFrame", (callback: () => void) => {
    frameId += 1;
    frames.set(frameId, callback);
    return frameId;
  });
  vi.stubGlobal("cancelAnimationFrame", (handle: number) => {
    frames.delete(handle);
  });
  vi.mocked(sendPlan).mockReset();
  vi.mocked(sendPlan).mockResolvedValue(ok);
  host = document.createElement("div");
  document.body.appendChild(host);
});

afterEach(async () => {
  render(null, host);
  await wait(10);
  host.remove();
  currentLayout.value = null;
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe("drawing the rows again", () => {
  const drawn = () => vi.spyOn(LayerRow.prototype, "render");
  const ids = (spy: ReturnType<typeof drawn>) => spy.mock.contexts.map((row) => (row as LayerRow).props.id);

  it("draws no row for a repaint that changes none, and only the row that changed", async () => {
    mount();
    const spy = drawn();
    currentLayout.value = { ...currentLayout.value!, layout: { ...currentLayout.value!.layout, root: { ...tree } } };
    await wait(10);
    expect(ids(spy)).toEqual([]);
    const renamed = { ...raw, root: { ...raw.root, children: raw.root.children.map((child: Raw) => (child.id === "title" ? { ...child, name: "Heading" } : child)) } };
    project.value = { ...project.value!, files: { "screens/login.json": renamed } };
    await wait(10);
    expect(ids(spy)).toEqual(["title"]);
    expect(el("layer-title-title").textContent).toBe("Heading");
  });

  it("draws the two rows that a selection leaves and enters", async () => {
    mount();
    el("layer-title").click();
    await wait(10);
    const spy = drawn();
    el("layer-card").click();
    await wait(10);
    expect(ids(spy).sort()).toEqual(["card", "title"]);
    expect(el("layer-card").getAttribute("aria-selected")).toBe("true");
    expect(el("layer-title").getAttribute("aria-selected")).toBe("false");
  });
});

describe("layers rows", () => {
  it("shows the name first and the id after it", () => {
    mount();
    const label = el("layer-card").querySelector(".layer-label")!;
    expect(label.children[0].textContent).toBe("Card");
    expect(label.children[1].textContent).toBe("card");
    expect(label.children[1].classList.contains("name")).toBe(true);
    const plain = el("layer-title").querySelector(".layer-label")!;
    expect(plain.children).toHaveLength(1);
    expect(plain.children[0].textContent).toBe("title");
  });

  it("lists a hidden node under its parent and marks it", () => {
    mount();
    const row = el("layer-ghost");
    expect(row.classList.contains("layer-hidden")).toBe(true);
    expect(row.getAttribute("aria-selected")).toBe("false");
    const merged = mergeHidden(tree, raw.root);
    expect(merged.children.map((child) => child.id)).toEqual(["title", "card", "email", "ghost"]);
    expect(merged.children[3].hidden).toBe(true);
  });
});

describe("layers editing", () => {
  it("toggles visibility from the eye", async () => {
    mount();
    el("layer-eye-title").click();
    await wait();
    expect(batchOf()).toEqual({ batch: [{ op: "node.set", screen: "login", id: "title", set: { visible: false } }], label: "hide title" });
    el("layer-eye-ghost").click();
    await wait();
    expect(batchOf(1)).toEqual({ batch: [{ op: "node.unset", screen: "login", id: "ghost", keys: ["visible"] }], label: "show ghost" });
  });

  it("has no eye on the root or on an instance child", () => {
    mount();
    expect(host.querySelector('[data-testid="layer-eye-root"]')).toBeNull();
    expect(host.querySelector('[data-testid="layer-eye-email.label"]')).toBeNull();
  });

  it("renames with a double click and Enter", async () => {
    mount();
    el("layer-title").dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    await wait();
    const input = el<HTMLInputElement>("layer-name-input");
    input.value = "Heading";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    await wait();
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    await wait();
    expect(batchOf()).toEqual({ batch: [{ op: "node.set", screen: "login", id: "title", set: { name: "Heading" } }], label: "rename title" });
  });

  it("cancels a rename with Escape", async () => {
    mount();
    el("layer-title").dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    await wait();
    el("layer-name-input").dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    await wait();
    expect(host.querySelector('[data-testid="layer-name-input"]')).toBeNull();
    expect(sendPlan).not.toHaveBeenCalled();
  });

  it("changes the id with Alt and a double click, and shows the server's path inline", async () => {
    mount();
    el("layer-title").dispatchEvent(new MouseEvent("dblclick", { bubbles: true, altKey: true }));
    await wait();
    const input = el<HTMLInputElement>("layer-id-input");
    const type = async (value: string) => {
      input.value = value;
      input.dispatchEvent(new Event("input", { bubbles: true }));
      await wait();
      input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
      await wait();
    };
    await type("Bad Id");
    expect(sendPlan).not.toHaveBeenCalled();
    expect(el("layer-edit-error").textContent).toContain("lowercase letters and digits");
    vi.mocked(sendPlan).mockResolvedValueOnce({
      ok: false,
      conflict: false,
      message: 'node id "card" is already used in screen "login"',
      code: "DUPLICATE_ID",
      hint: null,
      details: { opIndex: 0 },
    });
    await type("card");
    expect(batchOf()).toEqual({ batch: [{ op: "node.set", screen: "login", id: "title", set: { id: "card" } }], label: "change id of title" });
    expect(el("layer-edit-error").textContent).toContain('node id "card" is already used');
    expect(el("layer-edit-error").textContent).not.toContain("root.children");
    expect(el("layer-edit-error").getAttribute("role")).toBe("alert");
    await type("heading");
    expect(vi.mocked(sendPlan)).toHaveBeenCalledTimes(2);
    expect(selection.value.node).toBe("heading");
    expect(host.querySelector('[data-testid="layer-id-input"]')).toBeNull();
  });

  it("reads a node path from the error details", () => {
    expect(nodePathOf({ nodePath: "root.children[0]" })).toBe("root.children[0]");
    expect(nodePathOf({ diagnostics: [{ path: "a.b" }] })).toBe("a.b");
    expect(nodePathOf({ opIndex: 0 })).toBeNull();
    expect(nodePathOf(null)).toBeNull();
  });

  it("deletes with Delete, offers remove anyway when referenced, and resends with cascade", async () => {
    mount();
    selection.value = { ...selection.value, node: "email" };
    await wait();
    vi.mocked(sendPlan).mockResolvedValueOnce({
      ok: false,
      conflict: false,
      message: 'node "email" is still referenced',
      code: "REFERENCED",
      hint: "re-run with --cascade",
      details: { references: ["flows.json links 0"] },
    });
    host.querySelector('[role="tree"]')!.dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true, cancelable: true }));
    await wait();
    expect(batchOf()).toEqual({ batch: [{ op: "node.rm", screen: "login", id: "email" }], label: "delete email" });
    const alert = el("layers-alert");
    expect(alert.getAttribute("role")).toBe("alert");
    expect(alert.textContent).toContain('node "email" is still referenced');
    expect(alert.textContent).toContain("flows.json links 0");
    el("layers-alert-remove-anyway").click();
    await wait();
    expect(batchOf(1)).toEqual({ batch: [{ op: "node.rm", screen: "login", id: "email", cascade: true }], label: "delete email" });
    expect(host.querySelector('[data-testid="layers-alert"]')).toBeNull();
  });

  it("duplicates with Ctrl+D", async () => {
    mount();
    selection.value = { ...selection.value, node: "title" };
    await wait();
    host.querySelector('[role="tree"]')!.dispatchEvent(new KeyboardEvent("keydown", { key: "d", ctrlKey: true, bubbles: true, cancelable: true }));
    await wait();
    expect(batchOf()).toEqual({ batch: [{ op: "node.dup", screen: "login", id: "title", newId: "title-copy" }], label: "duplicate title" });
  });

  it("clears the alert when the selection changes", async () => {
    mount();
    selection.value = { ...selection.value, node: "email" };
    await wait();
    vi.mocked(sendPlan).mockResolvedValueOnce({ ok: false, conflict: true, currentRev: null, message: "Changed by another writer. Your edit was not applied." });
    host.querySelector('[role="tree"]')!.dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true, cancelable: true }));
    await wait();
    expect(el("layers-alert").textContent).toContain("Changed by another writer");
    selection.value = { ...selection.value, node: "title" };
    await wait();
    expect(host.querySelector('[data-testid="layers-alert"]')).toBeNull();
  });
});

describe("layers drag", () => {
  async function drag(from: string, over: string, y: number) {
    await wait(150);
    const row = el(`layer-${over}`);
    vi.spyOn(row, "getBoundingClientRect").mockReturnValue({ top: 0, height: 28, left: 0, right: 100, bottom: 28, width: 100, x: 0, y: 0, toJSON: () => ({}) });
    Object.defineProperty(document, "elementFromPoint", { configurable: true, value: () => row });
    el(`layer-${from}`).dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0, clientX: 5, clientY: 5 }));
    window.dispatchEvent(new MouseEvent("mousemove", { clientX: 30, clientY: y, buttons: 1 }));
    flushFrames();
    return async () => {
      window.dispatchEvent(new MouseEvent("mouseup", { clientX: 30, clientY: y }));
      await wait(5);
    };
  }

  it("drops into a frame as a move", async () => {
    mount();
    const drop = await drag("title", "card", 14);
    await wait();
    expect(el("layer-card").classList.contains("drop-into")).toBe(true);
    await drop();
    expect(batchOf()).toEqual({ batch: [{ op: "node.mv", screen: "login", id: "title", parent: "card" }], label: "move title into card" });
  });

  it("drops before and after a sibling as a reorder with an index", async () => {
    mount();
    const drop = await drag("title", "email", 26);
    await wait();
    expect(el("layer-email").classList.contains("drop-after")).toBe(true);
    await drop();
    expect(batchOf()).toEqual({ batch: [{ op: "node.mv", screen: "login", id: "title", parent: "root", index: 2 }], label: "move title" });
  });

  it("refuses a drop into an instance without sending", async () => {
    mount();
    const drop = await drag("title", "email", 14);
    await wait();
    await drop();
    expect(sendPlan).not.toHaveBeenCalled();
    expect(el("layers-alert").textContent).toContain(EDIT_THE_COMPONENT);
    expect(el("layers-alert-open-component").textContent).toBe("Open component");
  });
});

describe("layers rename keeps the keyboard", () => {
  async function startRename(id: string, alt = false) {
    el(`layer-${id}`).dispatchEvent(new MouseEvent("dblclick", { bubbles: true, altKey: alt }));
    await wait();
    return el<HTMLInputElement>(alt ? "layer-id-input" : "layer-name-input");
  }

  it("puts focus in the name input with the name selected", async () => {
    mount();
    const input = await startRename("card");
    expect(document.activeElement).toBe(input);
    expect(input.selectionStart).toBe(0);
    expect(input.selectionEnd).toBe(input.value.length);
  });

  it("puts focus in the id input with the id selected", async () => {
    mount();
    const input = await startRename("card", true);
    expect(document.activeElement).toBe(input);
    expect(input.selectionEnd).toBe(input.value.length);
  });

  it("does nothing to the tree while the input exists, even for keys that reach the tree", async () => {
    mount();
    selection.value = { ...selection.value, node: "title" };
    await wait();
    await startRename("card");
    const tree = host.querySelector('[role="tree"]')!;
    for (const key of ["Delete", "Backspace", "ArrowDown", "ArrowLeft"]) {
      tree.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
    }
    tree.dispatchEvent(new KeyboardEvent("keydown", { key: "d", ctrlKey: true, bubbles: true, cancelable: true }));
    await wait();
    expect(sendPlan).not.toHaveBeenCalled();
    expect(selection.value.node).toBe("title");
  });

  it("keys typed in the input stay in the input", async () => {
    mount();
    const input = await startRename("card");
    const keys = ["Backspace", "r", "Delete", "ArrowLeft"].map((key) => new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
    for (const event of keys) input.dispatchEvent(event);
    await wait();
    expect(sendPlan).not.toHaveBeenCalled();
    expect(keys.map((event) => event.defaultPrevented)).toEqual([false, false, false, false]);
  });
});

describe("layers drag is cheap and cancellable", () => {
  it("Escape during a drag cancels it and nothing is posted on release", async () => {
    mount();
    await wait(150);
    const row = el("layer-card");
    vi.spyOn(row, "getBoundingClientRect").mockReturnValue({ top: 0, height: 28, left: 0, right: 100, bottom: 28, width: 100, x: 0, y: 0, toJSON: () => ({}) });
    Object.defineProperty(document, "elementFromPoint", { configurable: true, value: () => row });
    el("layer-title").dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0, clientX: 5, clientY: 5 }));
    window.dispatchEvent(new MouseEvent("mousemove", { clientX: 30, clientY: 14, buttons: 1 }));
    flushFrames();
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    window.dispatchEvent(new MouseEvent("mouseup", { clientX: 30, clientY: 14 }));
    await wait(5);
    expect(sendPlan).not.toHaveBeenCalled();
    expect(host.querySelector(".drop-into")).toBeNull();
  });

  it("ten mouse moves in one frame look up the row once", async () => {
    mount();
    await wait(150);
    const row = el("layer-card");
    vi.spyOn(row, "getBoundingClientRect").mockReturnValue({ top: 0, height: 28, left: 0, right: 100, bottom: 28, width: 100, x: 0, y: 0, toJSON: () => ({}) });
    const lookup = vi.fn(() => row);
    Object.defineProperty(document, "elementFromPoint", { configurable: true, value: lookup });
    el("layer-title").dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0, clientX: 5, clientY: 5 }));
    for (let step = 0; step < 10; step += 1) window.dispatchEvent(new MouseEvent("mousemove", { clientX: 30 + step, clientY: 14, buttons: 1 }));
    expect(lookup).not.toHaveBeenCalled();
    flushFrames();
    expect(lookup).toHaveBeenCalledTimes(1);
    window.dispatchEvent(new MouseEvent("mouseup", { clientX: 40, clientY: 14 }));
    await wait(5);
  });

  it("binds its window listeners once, not on every render", async () => {
    const spy = vi.spyOn(window, "addEventListener");
    mount();
    await wait(150);
    selection.value = { ...selection.value, node: "title" };
    await wait(20);
    selection.value = { ...selection.value, node: "card" };
    await wait(20);
    const moves = spy.mock.calls.filter((call) => call[0] === "mousemove");
    expect(moves).toHaveLength(1);
  });
});

describe("a rename ends on blur", () => {
  async function open(id: string, text: string | null) {
    mount();
    el(`layer-${id}`).dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    await wait();
    const input = el<HTMLInputElement>("layer-name-input");
    if (text !== null) {
      input.value = text;
      input.dispatchEvent(new Event("input", { bubbles: true }));
      await wait();
    }
    return input;
  }

  const blur = async (input: HTMLInputElement) => {
    input.dispatchEvent(new FocusEvent("blur"));
    await wait(5);
  };

  it("commits a changed, non-empty name", async () => {
    const input = await open("title", "Heading");
    await blur(input);
    expect(sendPlan).toHaveBeenCalledTimes(1);
    expect(batchOf()).toEqual({ batch: [{ op: "node.set", screen: "login", id: "title", set: { name: "Heading" } }], label: "rename title" });
    expect(host.querySelector('[data-testid="layer-name-input"]')).toBeNull();
  });

  it("a press on another row takes the focus from the input and commits the name", async () => {
    const input = await open("title", "Heading");
    expect(document.activeElement).toBe(input);
    el("layer-card").dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0, clientX: 5, clientY: 5 }));
    await wait(5);
    expect(sendPlan).toHaveBeenCalledTimes(1);
    expect(batchOf()).toEqual({ batch: [{ op: "node.set", screen: "login", id: "title", set: { name: "Heading" } }], label: "rename title" });
    expect(host.querySelector('[data-testid="layer-name-input"]')).toBeNull();
    window.dispatchEvent(new MouseEvent("mouseup", { clientX: 5, clientY: 5 }));
  });

  it("sends nothing when the name did not change", async () => {
    const input = await open("card", null);
    await blur(input);
    expect(sendPlan).not.toHaveBeenCalled();
    expect(host.querySelector('[data-testid="layer-name-input"]')).toBeNull();
  });

  it("cancels on empty text", async () => {
    const input = await open("card", "");
    await blur(input);
    expect(sendPlan).not.toHaveBeenCalled();
    expect(host.querySelector('[data-testid="layer-name-input"]')).toBeNull();
  });

  it("Escape still cancels, and the blur that follows writes nothing", async () => {
    const input = await open("title", "Heading");
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    await wait();
    await blur(input);
    expect(sendPlan).not.toHaveBeenCalled();
  });

  it("Enter commits once, and the blur that follows writes nothing more", async () => {
    const input = await open("title", "Heading");
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    await wait();
    await blur(input);
    expect(sendPlan).toHaveBeenCalledTimes(1);
  });
});

describe("a Layers drag is always a Layers drag", () => {
  const BOX = { top: 0, height: 28, left: 0, right: 100, bottom: 28, width: 100, x: 0, y: 0, toJSON: () => ({}) };

  async function press(from: string, over: string | null) {
    mount();
    await wait(150);
    const row = over ? el(`layer-${over}`) : null;
    if (row) vi.spyOn(row, "getBoundingClientRect").mockReturnValue(BOX);
    Object.defineProperty(document, "elementFromPoint", { configurable: true, value: () => row });
    const down = new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0, clientX: 5, clientY: 5 });
    el(`layer-${from}`).dispatchEvent(down);
    window.dispatchEvent(new MouseEvent("mousemove", { clientX: 30, clientY: 14, buttons: 1 }));
    flushFrames();
    await wait();
    return down;
  }

  const marked = () => host.querySelector(".dragging");

  it("the press does not start a text selection or a native drag", async () => {
    const down = await press("title", "card");
    expect(down.defaultPrevented).toBe(true);
    const start = new Event("dragstart", { bubbles: true, cancelable: true });
    el("layer-title").dispatchEvent(start);
    expect(start.defaultPrevented).toBe(true);
  });

  it("the press inside the rename input is left to the input", async () => {
    mount();
    el("layer-title").dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    await wait();
    const down = new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0 });
    el("layer-name-input").dispatchEvent(down);
    expect(down.defaultPrevented).toBe(false);
  });

  it("rows are not selectable text, the rename input is", () => {
    const css = readFileSync(resolve(__dirname, "../../src/tools/tools.css"), "utf8");
    expect(css).toMatch(/\.layer-row\s*\{[^}]*user-select:\s*none/);
    expect(css).toMatch(/\.layer-row \.layer-edit\s*\{[^}]*user-select:\s*text/);
  });

  it("Escape cancels and no row stays marked", async () => {
    await press("title", "card");
    expect(marked()).not.toBeNull();
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    window.dispatchEvent(new MouseEvent("mouseup", { clientX: 30, clientY: 14 }));
    await wait(5);
    expect(sendPlan).not.toHaveBeenCalled();
    expect(marked()).toBeNull();
    expect(host.querySelector(".drop-into")).toBeNull();
  });

  it("the next drag after an Escape starts clean and is written", async () => {
    await press("title", "card");
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    await wait(5);
    el("layer-title").dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0, clientX: 5, clientY: 5 }));
    window.dispatchEvent(new MouseEvent("mousemove", { clientX: 30, clientY: 14, buttons: 1 }));
    flushFrames();
    window.dispatchEvent(new MouseEvent("mouseup", { clientX: 30, clientY: 14 }));
    await wait(5);
    expect(sendPlan).toHaveBeenCalledTimes(1);
  });

  it("a release outside every row clears the mark and writes nothing", async () => {
    await press("title", null);
    window.dispatchEvent(new MouseEvent("mouseup", { clientX: -40, clientY: -40 }));
    await wait(5);
    expect(sendPlan).not.toHaveBeenCalled();
    expect(marked()).toBeNull();
  });

  it("the window losing focus cancels the drag", async () => {
    await press("title", "card");
    window.dispatchEvent(new Event("blur"));
    await wait(5);
    expect(marked()).toBeNull();
    window.dispatchEvent(new MouseEvent("mouseup", { clientX: 30, clientY: 14 }));
    await wait(5);
    expect(sendPlan).not.toHaveBeenCalled();
  });

  it("a move with no button down means the release was lost, and cancels", async () => {
    await press("title", "card");
    window.dispatchEvent(new MouseEvent("mousemove", { clientX: 31, clientY: 14, buttons: 0 }));
    flushFrames();
    await wait(5);
    expect(marked()).toBeNull();
    window.dispatchEvent(new MouseEvent("mouseup", { clientX: 31, clientY: 14 }));
    await wait(5);
    expect(sendPlan).not.toHaveBeenCalled();
  });

  it("a lost pointer cancels the drag", async () => {
    await press("title", "card");
    window.dispatchEvent(new Event("pointercancel"));
    await wait(5);
    expect(marked()).toBeNull();
    expect(sendPlan).not.toHaveBeenCalled();
  });
});

describe("row drop rules", () => {
  it("maps the pointer position to a zone", () => {
    expect(zoneFor(0.1, "container")).toBe("before");
    expect(zoneFor(0.5, "container")).toBe("into");
    expect(zoneFor(0.9, "container")).toBe("after");
    expect(zoneFor(0.4, "leaf")).toBe("before");
    expect(zoneFor(0.6, "leaf")).toBe("after");
  });

  it("builds the drop for each zone", () => {
    expect(dropForRow(raw.root, "title", "card", "into")).toEqual({ parent: "card", anchor: { end: true } });
    expect(dropForRow(raw.root, "title", "email", "before")).toEqual({ parent: "root", anchor: { before: "email" } });
    expect(dropForRow(raw.root, "title", "email", "after")).toEqual({ parent: "root", anchor: { before: "ghost" } });
    expect(dropForRow(raw.root, "title", "ghost", "after")).toEqual({ parent: "root", anchor: { end: true } });
    expect(dropForRow(raw.root, "title", "title", "before")).toEqual({ noop: true });
  });

  it("refuses an instance, a descendant and an instance child", () => {
    expect(dropForRow(raw.root, "title", "email", "into")).toMatchObject({ refused: expect.stringContaining(EDIT_THE_COMPONENT), node: "email" });
    expect(dropForRow(raw.root, "card", "note", "into")).toMatchObject({ refused: 'cannot move "card" into itself or one of its descendants' });
    expect(dropForRow(raw.root, "title", "email.label", "before")).toMatchObject({ refused: expect.stringContaining(EDIT_THE_COMPONENT) });
    expect(dropForRow(raw.root, "title", "root", "before")).toMatchObject({ refused: expect.any(String) });
  });
});

describe("reaching a layer without the mouse, and its menu", () => {
  const items = () => [...document.querySelectorAll<HTMLButtonElement>('[data-testid="context-menu"] button')].map((item) => `${item.querySelector(".context-label")?.textContent}${item.disabled ? " (off)" : ""}`);
  const rightClick = (testid: string) => el(testid).dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 5, clientY: 5 }));
  let menuHost: HTMLElement;

  beforeEach(() => {
    menuHost = document.createElement("div");
    document.body.appendChild(menuHost);
    render(h(ContextMenu, {}), menuHost);
  });

  afterEach(() => {
    closeMenu();
    render(null, menuHost);
    menuHost.remove();
  });

  it("opens the parents of a layer selected elsewhere and scrolls to it, but lets a person close them again", async () => {
    const scrolled = vi.fn();
    Element.prototype.scrollIntoView = scrolled as unknown as typeof Element.prototype.scrollIntoView;
    mount();
    el("layer-card").querySelector<HTMLElement>(".twisty")!.click();
    await wait(10);
    expect(host.querySelector('[data-testid="layer-note"]')).toBeNull();
    selection.value = { ...selection.value, node: "note" };
    await vi.waitFor(() => {
      expect(el("layer-note").getAttribute("aria-selected")).toBe("true");
      expect(scrolled).toHaveBeenCalled();
    });
    el("layer-card").querySelector<HTMLElement>(".twisty")!.click();
    await wait(20);
    expect(host.querySelector('[data-testid="layer-note"]')).toBeNull();
  });

  it("renames with F2 and with Enter", async () => {
    for (const key of ["F2", "Enter"]) {
      mount();
      selection.value = { ...selection.value, node: "title" };
      await wait(10);
      host.querySelector('[role="tree"]')!.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
      await vi.waitFor(() => expect(el("layer-name-input")).toBe(document.activeElement));
      render(null, host);
      await wait(10);
    }
  });

  it("lists what a layer can do, and moves it one place", async () => {
    mount();
    rightClick("layer-title");
    await wait(10);
    expect(selection.value.node).toBe("title");
    expect(items()).toEqual(["Duplicate", "Rename", "Change id", "Move earlier (off)", "Move later", "Make component", "Delete"]);
    document.querySelector<HTMLElement>('[data-testid="menu-later"]')!.click();
    await wait(10);
    expect(batchOf().batch).toEqual([{ op: "node.mv", screen: "login", id: "title", parent: "root", index: 1 }]);
    expect(document.querySelector('[data-testid="context-menu"]')).toBeNull();
  });

  it("offers the component of an instance, and only that for a layer inside it", async () => {
    mount();
    rightClick("layer-email");
    await wait(10);
    expect(items()[0]).toBe("Open component");
    expect(items()).not.toContain("Make component");
    rightClick("layer-email.label");
    await wait(10);
    expect(items()).toEqual(["Open component"]);
  });

  it("starts the id field from the menu", async () => {
    mount();
    rightClick("layer-title");
    await wait(10);
    document.querySelector<HTMLElement>('[data-testid="menu-change-id"]')!.click();
    await vi.waitFor(() => expect((el("layer-id-input") as HTMLInputElement).value).toBe("title"));
  });

  it("keeps the eye button of the selected row in the tab order", async () => {
    mount();
    selection.value = { ...selection.value, node: "title" };
    await wait(10);
    expect(el("layer-eye-title").tabIndex).toBe(0);
    expect(el("layer-eye-card").tabIndex).toBe(-1);
  });
});
