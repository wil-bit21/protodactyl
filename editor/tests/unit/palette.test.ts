import { h, render } from "preact";
import { act } from "preact/test-utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import raw from "./fixtures/commands.json";
import { activityOpen } from "../../src/shell/activity-state";
import { paletteActions, registerPaletteAction, type PaletteAction } from "../../src/palette/actions";
import type { CliCommand } from "../../src/palette/commands";
import { rank } from "../../src/palette/fuzzy";
import { Palette, closePalette, installPaletteKeys, openPalette, paletteOpen } from "../../src/palette/Palette";
import { RECENT_KEY, RECENT_LIMIT, pushRecent, recentIds } from "../../src/palette/recent";
import { send, sendPlan } from "../../src/ops";
import { undo, redo } from "../../src/history";
import { project, resetStore, selection, view } from "../../src/store";

vi.mock("../../src/ops", async () => (await import("./ops-mock")).opsMock());
vi.mock("../../src/history", async () => {
  const { signal } = await import("@preact/signals");
  const step = async () => ({ ok: true, label: "x", via: undefined });
  return {
    undo: vi.fn(step),
    redo: vi.fn(step),
    canUndo: signal(true),
    canRedo: signal(true),
    undoLabel: signal("add note"),
    redoLabel: signal(null),
  };
});

const commands = raw as CliCommand[];
const item = (id: string, title: string, keywords: string[] = []) => ({ id, title, keywords });

describe("fuzzy ranking of whole names", () => {
  it("puts the title that holds the words side by side first", () => {
    const tokens = [item("a", "Go to token: color.on-primary"), item("b", "Go to token: color.primary")];
    expect(rank(tokens, "go to token color.primary").map((entry) => entry.id)).toEqual(["b", "a"]);
    expect(rank(tokens, "color.primary")[0].id).toBe("b");
  });
});

describe("fuzzy ranking", () => {
  const items = [
    item("a", "token set"),
    item("b", "node set"),
    item("c", "screen set"),
    item("d", "annotation add"),
    item("e", "Go to screen"),
    item("f", "Undo"),
  ];

  it("reads dots, dashes and underscores in the query as spaces", () => {
    const list = [item("a", "node set"), item("b", "screen set")];
    expect(rank(list, "node.set").map((entry) => entry.id)).toEqual(["a"]);
    expect(rank(list, "node-set").map((entry) => entry.id)).toEqual(["a"]);
    expect(rank(list, "node_set").map((entry) => entry.id)).toEqual(["a"]);
  });

  it("reads a plural as its singular and ranks a keyword that is the whole word above a part of the title", () => {
    const list = [item("a", "flow link", ["screen"]), item("b", "x screenshot")];
    expect(rank(list, "link screens").map((entry) => entry.id)).toEqual(["a"]);
    const both = [item("sub", "xremovex"), item("kw", "node rm", ["remove"])];
    expect(rank(both, "remove").map((entry) => entry.id)).toEqual(["kw", "sub"]);
  });

  it("puts a prefix before a word start before a substring before scattered letters", () => {
    const list = [item("sub", "xnodex"), item("scatter", "n-o-d-e"), item("word", "go node"), item("prefix", "node")];
    expect(rank(list, "node").map((entry) => entry.id)).toEqual(["prefix", "word", "sub", "scatter"]);
  });

  it("needs every word of the query and matches each at a word start", () => {
    expect(rank(items, "tok set").map((entry) => entry.id)).toEqual(["a"]);
    expect(rank(items, "set").map((entry) => entry.id)).toEqual(["a", "b", "c"]);
  });

  it("is case blind and drops what does not match", () => {
    expect(rank(items, "UNDO").map((entry) => entry.id)).toEqual(["f"]);
    expect(rank(items, "zzz")).toEqual([]);
  });

  it("reads the keywords too, after the title", () => {
    const list = [item("k", "Switch mode", ["dark", "light", "theme"]), item("t", "Theme tokens")];
    expect(rank(list, "theme").map((entry) => entry.id)).toEqual(["t", "k"]);
  });

  it("with no query lists the recent ones first, newest first, then the rest as given", () => {
    expect(rank(items, "", ["c", "a"]).map((entry) => entry.id)).toEqual(["c", "a", "b", "d", "e", "f"]);
  });

  it("breaks a tie by recency", () => {
    expect(rank(items, "set", ["c"]).map((entry) => entry.id)).toEqual(["c", "a", "b"]);
  });

  it("does not let recency lift a worse match over a better one", () => {
    const list = [item("w", "a node thing"), item("p", "node")];
    expect(rank(list, "node", ["w"]).map((entry) => entry.id)).toEqual(["p", "w"]);
  });

  it("keeps the given order for equal scores", () => {
    const list = [item("x", "set a"), item("y", "set b"), item("z", "set c")];
    expect(rank(list, "set").map((entry) => entry.id)).toEqual(["x", "y", "z"]);
  });
});

describe("recent commands", () => {
  beforeEach(() => localStorage.clear());

  it("lists the newest first and keeps each once", () => {
    pushRecent("a");
    pushRecent("b");
    pushRecent("a");
    expect(recentIds()).toEqual(["a", "b"]);
  });

  it("keeps a limited number", () => {
    for (let index = 0; index < RECENT_LIMIT + 5; index += 1) pushRecent(`id${index}`);
    expect(recentIds()).toHaveLength(RECENT_LIMIT);
    expect(recentIds()[0]).toBe(`id${RECENT_LIMIT + 4}`);
  });

  it("survives what a broken store holds", () => {
    localStorage.setItem(RECENT_KEY, "{not json");
    expect(recentIds()).toEqual([]);
    localStorage.setItem(RECENT_KEY, JSON.stringify([1, "ok", null]));
    expect(recentIds()).toEqual(["ok"]);
  });
});

describe("the action registry", () => {
  const make = (id: string): PaletteAction => ({ id, title: id, group: "edit", run: () => {} });

  it("lists what is registered, and a returned function takes it out once", () => {
    const off = registerPaletteAction(make("registry-one"));
    expect(paletteActions().map((entry) => entry.id)).toContain("registry-one");
    off();
    off();
    expect(paletteActions().map((entry) => entry.id)).not.toContain("registry-one");
  });

  it("replaces an action registered again under the same id", () => {
    const first = registerPaletteAction({ ...make("registry-two"), title: "first" });
    const second = registerPaletteAction({ ...make("registry-two"), title: "second" });
    expect(paletteActions().filter((entry) => entry.id === "registry-two").map((entry) => entry.title)).toEqual(["second"]);
    first();
    expect(paletteActions().some((entry) => entry.id === "registry-two")).toBe(true);
    second();
    expect(paletteActions().some((entry) => entry.id === "registry-two")).toBe(false);
  });
});

describe("the palette", () => {
  let host: HTMLElement;
  let outside: HTMLInputElement;
  let stop: () => void;
  const cleanups: (() => void)[] = [];

  const q = <T extends Element = HTMLElement>(testid: string) => host.querySelector(`[data-testid="${testid}"]`) as T | null;
  const input = () => q<HTMLInputElement>("palette-input")!;
  const ids = () => [...host.querySelectorAll('[data-testid="palette-item"]')].map((entry) => (entry as HTMLElement).dataset.id);
  const settle = () => act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 0));
  });

  async function type(testid: string, value: string) {
    const field = q<HTMLInputElement | HTMLTextAreaElement>(testid)!;
    await act(async () => {
      field.value = value;
      field.dispatchEvent(new Event("input", { bubbles: true }));
    });
  }

  async function press(target: Element, key: string, init: KeyboardEventInit = {}) {
    const event = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...init });
    await act(async () => {
      target.dispatchEvent(event);
    });
    return event;
  }

  async function open(load: () => Promise<CliCommand[]> = async () => commands) {
    await act(async () => {
      render(h(Palette, { loadCommands: load }), host);
    });
    await act(async () => {
      openPalette();
    });
    await settle();
  }

  beforeEach(() => {
    resetStore();
    localStorage.clear();
    closePalette();
    host = document.createElement("div");
    document.body.appendChild(host);
    outside = document.createElement("input");
    document.body.appendChild(outside);
    stop = installPaletteKeys(window);
    vi.mocked(send).mockReset();
    vi.mocked(sendPlan).mockClear();
    vi.mocked(send).mockResolvedValue({ ok: true, projectRev: "p1", changed: [], fileRevs: {}, entry: null });
    vi.mocked(undo).mockClear();
    vi.mocked(redo).mockClear();
    activityOpen.value = false;
    project.value = { screens: { login: {}, home: {} }, manifest: {}, tokens: { $modes: ["light", "dark"] }, components: {}, flows: null, files: {}, reports: [], imports: [], skipped: { reports: 0, imports: 0 }, projectRev: "p1" } as never;
  });

  afterEach(async () => {
    stop();
    for (const off of cleanups.splice(0)) off();
    await act(async () => {
      render(null, host);
    });
    host.remove();
    outside.remove();
    closePalette();
  });

  it("opens with Ctrl+K from inside a text field, focuses its input and closes with Escape back to that field", async () => {
    await act(async () => {
      render(h(Palette, { loadCommands: async () => commands }), host);
    });
    outside.focus();
    const event = await press(outside, "k", { ctrlKey: true });
    expect(event.defaultPrevented).toBe(true);
    await settle();
    expect(paletteOpen.value).toBe(true);
    expect(document.activeElement).toBe(input());
    await press(input(), "Escape");
    expect(paletteOpen.value).toBe(false);
    expect(q("palette-input")).toBeNull();
    expect(document.activeElement).toBe(outside);
  });

  it("opens with the Command key too", async () => {
    await act(async () => {
      render(h(Palette, { loadCommands: async () => commands }), host);
    });
    await press(document.body, "k", { metaKey: true });
    expect(paletteOpen.value).toBe(true);
  });

  it("finds a CLI command by part of its name and an editor action by its words", async () => {
    await open();
    await type("palette-input", "tok set");
    expect(ids()[0]).toBe("cli:token set");
    await type("palette-input", "undo");
    expect(ids()).toContain("cli:undo");
    await type("palette-input", "dark");
    expect(ids()).toContain("action:switch-mode");
  });

  it("offers every screen of the project to go to", async () => {
    await open();
    await type("palette-input", "go login");
    expect(ids()[0]).toBe("action:go:screen:login");
    await press(input(), "Enter");
    expect(selection.value.screen).toBe("login");
    expect(paletteOpen.value).toBe(false);
  });

  it("moves with the arrows, runs the chosen action with Enter and closes", async () => {
    const run = vi.fn();
    cleanups.push(registerPaletteAction({ id: "test-a", title: "Zebra one", group: "view", run }));
    cleanups.push(registerPaletteAction({ id: "test-b", title: "Zebra two", group: "view", run: vi.fn() }));
    await open();
    await type("palette-input", "zebra");
    expect(ids()).toEqual(["action:test-a", "action:test-b"]);
    await press(input(), "ArrowDown");
    await press(input(), "ArrowUp");
    expect(host.querySelector('[data-testid="palette-item"][aria-selected="true"]')?.getAttribute("data-id")).toBe("action:test-a");
    await press(input(), "Enter");
    expect(run).toHaveBeenCalledTimes(1);
    expect(paletteOpen.value).toBe(false);
  });

  it("wraps at both ends", async () => {
    cleanups.push(registerPaletteAction({ id: "test-c", title: "Yak one", group: "view", run: vi.fn() }));
    cleanups.push(registerPaletteAction({ id: "test-d", title: "Yak two", group: "view", run: vi.fn() }));
    await open();
    await type("palette-input", "yak");
    await press(input(), "ArrowUp");
    expect(host.querySelector('[aria-selected="true"]')?.getAttribute("data-id")).toBe("action:test-d");
    await press(input(), "ArrowDown");
    expect(host.querySelector('[aria-selected="true"]')?.getAttribute("data-id")).toBe("action:test-c");
  });

  it("does not offer an action that is not enabled", async () => {
    cleanups.push(registerPaletteAction({ id: "test-e", title: "Walrus", group: "view", enabled: () => false, run: vi.fn() }));
    await open();
    await type("palette-input", "walrus");
    expect(ids()).toEqual([]);
  });

  it("opens a form for node set and sends exactly the batch the CLI builds, labelled like the CLI", async () => {
    await open();
    await type("palette-input", "node set");
    expect(ids()[0]).toBe("cli:node set");
    await press(input(), "Enter");
    expect(q("palette-form")).not.toBeNull();
    await type("palette-field-node", "login/title");
    await type("palette-field-pairs", "text=Hello\nfill={color.primary}");
    await press(q("palette-field-node")!, "Enter");
    await settle();
    expect(send).toHaveBeenCalledTimes(1);
    expect(send).toHaveBeenCalledWith(
      [{ op: "node.set", screen: "login", id: "title", set: { text: "Hello", fill: "{color.primary}" } }],
      "node set login/title",
    );
    expect(paletteOpen.value).toBe(false);
  });

  it("submits a text area with Ctrl+Enter and lets Enter make a new line", async () => {
    await open();
    await type("palette-input", "node set");
    await press(input(), "Enter");
    await type("palette-field-node", "login/title");
    await type("palette-field-pairs", "text=Hello");
    const plain = await press(q("palette-field-pairs")!, "Enter");
    expect(plain.defaultPrevented).toBe(false);
    expect(send).not.toHaveBeenCalled();
    await press(q("palette-field-pairs")!, "Enter", { ctrlKey: true });
    await settle();
    expect(send).toHaveBeenCalledTimes(1);
  });

  it("names a missing required argument inline and sends nothing", async () => {
    await open();
    await type("palette-input", "node set");
    await press(input(), "Enter");
    await type("palette-field-node", "login/title");
    await press(q("palette-field-node")!, "Enter");
    expect(q("palette-error-pairs")?.textContent).toContain("required");
    expect(q("palette-error-pairs")?.getAttribute("role")).toBe("alert");
    expect(send).not.toHaveBeenCalled();
    expect(q("palette-form")).not.toBeNull();
  });

  it("shows the server's refusal under the argument it names and keeps what was typed", async () => {
    vi.mocked(send).mockResolvedValue({
      ok: false,
      conflict: false,
      message: 'node "nope" not found on screen "login"',
      code: "NODE_NOT_FOUND",
      hint: "the nodes on login are: title, cta",
      details: { node: "nope", screen: "login", opIndex: 0 },
    });
    await open();
    await type("palette-input", "node set");
    await press(input(), "Enter");
    await type("palette-field-node", "login/nope");
    await type("palette-field-pairs", "text=Hello");
    await press(q("palette-field-node")!, "Enter");
    await settle();
    const alert = q("palette-error-node")!;
    expect(alert.getAttribute("role")).toBe("alert");
    expect(alert.textContent).toContain('node "nope" not found');
    expect(alert.textContent).toContain("the nodes on login are: title, cta");
    expect(q<HTMLInputElement>("palette-field-node")!.value).toBe("login/nope");
    expect(q<HTMLTextAreaElement>("palette-field-pairs")!.value).toBe("text=Hello");
    expect(paletteOpen.value).toBe(true);
  });

  it("shows an error that names no argument for the whole form", async () => {
    vi.mocked(send).mockResolvedValue({ ok: false, conflict: false, message: "change rejected", code: "VALIDATION_FAILED", hint: null, details: null });
    await open();
    await type("palette-input", "node set");
    await press(input(), "Enter");
    await type("palette-field-node", "login/title");
    await type("palette-field-pairs", "text=Hello");
    await press(q("palette-field-node")!, "Enter");
    await settle();
    expect(q("palette-error")?.textContent).toContain("change rejected");
    expect(q("palette-error")?.getAttribute("role")).toBe("alert");
  });

  it("shows a write lock as busy and a revision conflict as the server words it", async () => {
    vi.mocked(send).mockResolvedValueOnce({
      ok: false,
      conflict: false,
      message: "another write is in progress",
      code: "WRITE_LOCKED",
      hint: null,
      details: { reason: "write_locked" },
    });
    await open();
    await type("palette-input", "token rm");
    await press(input(), "Enter");
    await type("palette-field-path", "color.old");
    await press(q("palette-field-path")!, "Enter");
    await settle();
    expect(q("palette-error")?.textContent).toMatch(/busy/i);
    expect(q("palette-error")?.textContent).not.toMatch(/changed by another/i);
    vi.mocked(send).mockResolvedValueOnce({ ok: false, conflict: true, currentRev: "p2", message: "the project changed since you loaded it", hint: "reload" });
    await press(q("palette-field-path")!, "Enter");
    await settle();
    expect(q("palette-error")?.textContent).toContain("the project changed since you loaded it");
  });

  it("reads the current file for a command that needs it, through a plan", async () => {
    await open();
    await type("palette-input", "component set");
    await press(input(), "Enter");
    await type("palette-field-id", "button");
    await type("palette-field-node", "label");
    await type("palette-field-pairs", "opacity=0.5");
    await press(q("palette-field-id")!, "Enter");
    await settle();
    expect(sendPlan).toHaveBeenCalledTimes(1);
  });

  it("shows a command that runs outside the editor as a command line to copy, and sends nothing", async () => {
    const writeText = vi.fn(async () => {});
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    await open();
    await type("palette-input", "compare");
    expect(ids()[0]).toBe("cli:compare");
    await press(input(), "Enter");
    expect(q("palette-command-line")?.textContent).toBe("protodactyl compare");
    await type("palette-field-screen", "login");
    await type("palette-field-target", "web");
    expect(q("palette-command-line")?.textContent).toBe("protodactyl compare login --target web");
    await act(async () => {
      q("palette-copy")!.click();
    });
    expect(writeText).toHaveBeenCalledWith("protodactyl compare login --target web");
    expect(send).not.toHaveBeenCalled();
    expect(q("palette-submit")).toBeNull();
  });

  it("sends undo and redo to the history and never as ops", async () => {
    await open();
    await type("palette-input", "undo");
    const row = host.querySelector('[data-id="cli:undo"]') as HTMLElement;
    await act(async () => {
      row.click();
    });
    await settle();
    expect(undo).toHaveBeenCalledTimes(1);
    expect(send).not.toHaveBeenCalled();
    expect(paletteOpen.value).toBe(false);
    await act(async () => {
      openPalette();
    });
    await type("palette-input", "redo");
    await press(input(), "Enter");
    await settle();
    expect(redo).toHaveBeenCalledTimes(1);
  });

  it("opens the activity list for history", async () => {
    await open();
    await type("palette-input", "history");
    expect(ids()[0]).toBe("cli:history");
    await press(input(), "Enter");
    expect(activityOpen.value).toBe(true);
    expect(paletteOpen.value).toBe(false);
  });

  it("puts the commands run before first, newest first", async () => {
    await open();
    await type("palette-input", "node rm");
    await press(input(), "Enter");
    await act(async () => closePalette());
    await act(async () => openPalette());
    await type("palette-input", "history");
    await press(input(), "Enter");
    await act(async () => openPalette());
    await settle();
    expect(ids().slice(0, 2)).toEqual(["cli:history", "cli:node rm"]);
  });

  it("leaves Ctrl+Z, Delete and the arrows to the field and does not let them reach the editor behind it", async () => {
    await open();
    const seen = vi.fn();
    window.addEventListener("keydown", seen);
    cleanups.push(() => window.removeEventListener("keydown", seen));
    await type("palette-input", "node");
    await press(input(), "z", { ctrlKey: true });
    await press(input(), "Delete");
    await press(input(), "Backspace");
    expect(seen).not.toHaveBeenCalled();
    await type("palette-input", "");
    await press(input(), "z", { ctrlKey: true });
    expect(seen).not.toHaveBeenCalled();
  });

  it("shows a message when the command list cannot be loaded and still offers the editor's own actions", async () => {
    await open(async () => {
      throw new Error("offline");
    });
    expect(q("palette-notice")?.textContent).toContain("commands");
    expect(ids()).toContain("action:undo");
  });

  it("switches views for the editor actions", async () => {
    await open();
    await type("palette-input", "flows");
    await press(input(), "Enter");
    expect(view.value).toBe("flows");
  });
  const choosing = async (testid: string, value: string) => {
    const field = q<HTMLSelectElement>(testid)!;
    await act(async () => {
      field.value = value;
      field.dispatchEvent(new Event("change", { bubbles: true }));
    });
  };

  const refuse = (message: string, details: unknown) =>
    vi.mocked(send).mockResolvedValue({ ok: false, conflict: false, message, code: "X", hint: null, details });

  async function openNodeAdd(id: string, parent: string) {
    await open();
    await type("palette-input", "node add");
    await press(input(), "Enter");
    await type("palette-field-screen", "login");
    await type("palette-field-parent", parent);
    await choosing("palette-field-type", "text");
    await type("palette-field-id", id);
    await press(q("palette-field-id")!, "Enter");
    await settle();
  }

  it("lists each command once: the editor actions that repeat a command are left out", async () => {
    await open();
    for (const [word, cli, action] of [
      ["undo", "cli:undo", "action:undo"],
      ["redo", "cli:redo", "action:redo"],
      ["history", "cli:history", "action:open-activity"],
      ["validate", "cli:validate", "action:open-problems"],
    ]) {
      await type("palette-input", word);
      expect(ids(), word).toContain(cli);
      expect(ids(), word).not.toContain(action);
    }
  });

  it("finds history by the words of the activity list and validate by the words of the problems list", async () => {
    await open();
    await type("palette-input", "activity");
    expect(ids()[0]).toBe("cli:history");
    await type("palette-input", "problems");
    expect(ids()[0]).toBe("cli:validate");
    await type("palette-input", "revert");
    expect(ids()[0]).toBe("cli:undo");
  });

  it("shows the refusal under an argument only when the server names it", async () => {
    refuse('node id "title" is already used in screen "login"', { opIndex: 0 });
    await openNodeAdd("title", "root");
    expect(q("palette-error")?.textContent).toContain("already used");
    expect(host.querySelector('[data-testid^="palette-error-"]')).toBeNull();
    expect(paletteOpen.value).toBe(true);
  });

  it("shows an unknown parent under Parent, the argument whose value the server names", async () => {
    refuse('node "ghost" not found in screen "login"', { node: "ghost", screen: "login", opIndex: 0 });
    await openNodeAdd("zz", "ghost");
    expect(q("palette-error-parent")?.textContent).toContain("not found");
    expect(q("palette-error-screen")).toBeNull();
    expect(q("palette-error-id")).toBeNull();
    expect(q("palette-error")).toBeNull();
  });

  it("shows an argument the details name outright", async () => {
    refuse("bad value", { field: "pairs" });
    await open();
    await type("palette-input", "node set");
    await press(input(), "Enter");
    await type("palette-field-node", "login/title");
    await type("palette-field-pairs", "text=1");
    await press(q("palette-field-node")!, "Enter");
    await settle();
    expect(q("palette-error-pairs")?.textContent).toContain("bad value");
    expect(q("palette-error")).toBeNull();
  });

  it("puts the keyboard back in the form after a refusal: on the field it names, else the first field, with Apply usable", async () => {
    refuse("bad value", { field: "pairs" });
    await open();
    await type("palette-input", "node set");
    await press(input(), "Enter");
    await type("palette-field-node", "login/title");
    await type("palette-field-pairs", "text=1");
    await act(async () => {
      q<HTMLButtonElement>("palette-submit")!.click();
    });
    await settle();
    expect(document.activeElement).toBe(q("palette-field-pairs"));
    expect(q<HTMLButtonElement>("palette-submit")!.disabled).toBe(false);
    refuse("change rejected", null);
    await act(async () => {
      q<HTMLButtonElement>("palette-submit")!.click();
    });
    await settle();
    expect(q("palette-error")?.textContent).toContain("change rejected");
    expect(document.activeElement).toBe(q("palette-field-node"));
    expect(q<HTMLButtonElement>("palette-submit")!.disabled).toBe(false);
  });

  it("shows a failure that is thrown as a message and leaves the form usable", async () => {
    vi.mocked(send).mockRejectedValue(new Error("offline"));
    await open();
    await type("palette-input", "token rm");
    await press(input(), "Enter");
    await type("palette-field-path", "color.old");
    await press(q("palette-field-path")!, "Enter");
    await settle();
    expect(q("palette-error")?.textContent).toContain("offline");
    expect(q<HTMLButtonElement>("palette-submit")!.disabled).toBe(false);
    expect(document.activeElement).toBe(q("palette-field-path"));
  });

  it("keeps every key off the editor behind it, closes on Escape, and pulls focus back, even when focus was lost", async () => {
    await open();
    await type("palette-input", "token rm");
    await press(input(), "Enter");
    const seen = vi.fn();
    window.addEventListener("keydown", seen);
    cleanups.push(() => window.removeEventListener("keydown", seen));
    (document.activeElement as HTMLElement).blur();
    expect(document.activeElement).toBe(document.body);
    const del = await press(document.body, "Delete");
    await press(document.body, "v");
    await press(document.body, "z", { ctrlKey: true });
    expect(seen).not.toHaveBeenCalled();
    expect(del.defaultPrevented).toBe(true);
    expect(host.contains(document.activeElement)).toBe(true);
    expect(paletteOpen.value).toBe(true);
    (document.activeElement as HTMLElement).blur();
    await press(document.body, "Escape");
    expect(paletteOpen.value).toBe(false);
    expect(seen).not.toHaveBeenCalled();
  });

  it("posts once when a form is submitted twice in one tick", async () => {
    await open();
    await type("palette-input", "token rm");
    await press(input(), "Enter");
    await type("palette-field-path", "color.old");
    await act(async () => {
      const field = q("palette-field-path")!;
      for (let step = 0; step < 3; step += 1) field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    });
    await settle();
    expect(send).toHaveBeenCalledTimes(1);
  });

  it("finds a command by the words a person would use", async () => {
    await open();
    const first = async (query: string) => {
      await type("palette-input", query);
      return ids().slice(0, 3);
    };
    expect(await first("delete node")).toContain("cli:node rm");
    expect((await first("delete node"))[0]).toBe("cli:node rm");
    expect((await first("remove node"))[0]).toBe("cli:node rm");
    expect((await first("new screen"))[0]).toBe("cli:screen add");
    expect((await first("add screen"))[0]).toBe("cli:screen add");
    expect((await first("delete screen"))[0]).toBe("cli:screen rm");
    expect(await first("rename")).toEqual(expect.arrayContaining(["cli:screen rename", "cli:token rename"]));
    expect((await first("duplicate"))[0]).toBe("cli:node dup");
    expect(await first("copy node")).toContain("cli:node dup");
    await type("palette-input", "colour");
    expect(ids().slice(0, 6)).toEqual(expect.arrayContaining(["cli:token set", "cli:node set"]));
    expect((await first("node.set"))[0]).toBe("cli:node set");
    expect((await first("node-set"))[0]).toBe("cli:node set");
    expect(await first("move node")).toContain("cli:node mv");
  });

  it("finds the commands for what a person wants to do to a node, a token or a link", async () => {
    await open();
    const first = async (query: string) => {
      await type("palette-input", query);
      return ids().slice(0, 3);
    };
    expect((await first("new token"))[0]).toBe("cli:token set");
    expect((await first("move up"))[0]).toBe("cli:node mv");
    expect((await first("hide"))[0]).toBe("cli:node set");
    expect((await first("padding"))[0]).toBe("cli:node set");
    expect((await first("resize"))[0]).toBe("cli:node set");
    expect((await first("export png"))[0]).toBe("cli:render");
    expect((await first("link screens"))[0]).toBe("cli:flow link");
    expect((await first("set start screen"))[0]).toBe("cli:flow start");
    expect(await first("make component")).toContain("cli:component add");
  });

  it("shows a bad token value under Value, because the refusal is the one a value gets", async () => {
    vi.mocked(send).mockResolvedValue({
      ok: false,
      conflict: false,
      message: 'value "notacolor" does not fit token type color',
      code: "INVALID_VALUE",
      hint: null,
      details: { opIndex: 0 },
    });
    await open();
    await type("palette-input", "token set");
    await press(input(), "Enter");
    await type("palette-field-path", "color.x");
    await type("palette-field-value", "notacolor");
    await press(q("palette-field-path")!, "Enter");
    await settle();
    expect(q("palette-error-value")?.textContent).toContain("does not fit");
    expect(q("palette-error")).toBeNull();
    expect(document.activeElement).toBe(q("palette-field-value"));
  });
});
