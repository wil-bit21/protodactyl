import { h, render } from "preact";
import { afterEach, describe, expect, it } from "vitest";
import { Layers } from "../../src/panels/Layers";
import { currentLayout } from "../../src/panels/layout-state";
import { addedIds } from "../../src/panels/tree";
import { project, resetStore, selection } from "../../src/store";
import type { LayoutNode } from "../../src/panels/geometry";
import { isInstanceChild, keyNavigate, visibleRows } from "../../src/panels/tree";
import { latestActivityScreen, screenRows, stepRow, thumbnailKey } from "../../src/panels/screens-model";

function node(id: string, children: LayoutNode[] = []): LayoutNode {
  return { id, type: "frame", box: [0, 0, 10, 10], size: { w: "fill", h: "fill" }, resolved: {}, tokens: {}, children };
}

const tree = node("root", [node("title"), node("submit", [node("submit.label")]), node("footer")]);

describe("layers tree", () => {
  it("lists rows in depth order and hides collapsed children", () => {
    expect(visibleRows(tree, new Set()).map((row) => row.id)).toEqual(["root", "title", "submit", "submit.label", "footer"]);
    expect(visibleRows(tree, new Set(["submit"])).map((row) => row.id)).toEqual(["root", "title", "submit", "footer"]);
    expect(visibleRows(tree, new Set()).map((row) => row.depth)).toEqual([0, 1, 1, 2, 1]);
  });

  it("marks instance children for italics", () => {
    expect(isInstanceChild("submit.label")).toBe(true);
    expect(isInstanceChild("submit")).toBe(false);
  });

  it("layers_arrow_keys_walk_tree", () => {
    const rows = visibleRows(tree, new Set());
    expect(keyNavigate(rows, new Set(), "root", "ArrowDown")).toEqual({ select: "title" });
    expect(keyNavigate(rows, new Set(), "submit.label", "ArrowDown")).toEqual({ select: "footer" });
    expect(keyNavigate(rows, new Set(), "footer", "ArrowDown")).toEqual({ select: "footer" });
    expect(keyNavigate(rows, new Set(), "title", "ArrowUp")).toEqual({ select: "root" });
    expect(keyNavigate(rows, new Set(), null, "ArrowDown")).toEqual({ select: "root" });
  });

  it("left collapses then walks to the parent, right expands then walks in", () => {
    const rows = visibleRows(tree, new Set());
    expect(keyNavigate(rows, new Set(), "submit", "ArrowLeft")).toEqual({ collapse: "submit" });
    expect(keyNavigate(rows, new Set(["submit"]), "submit", "ArrowRight")).toEqual({ expand: "submit" });
    expect(keyNavigate(rows, new Set(), "submit", "ArrowRight")).toEqual({ select: "submit.label" });
    expect(keyNavigate(rows, new Set(), "submit.label", "ArrowLeft")).toEqual({ select: "submit" });
    expect(keyNavigate(rows, new Set(), "title", "ArrowRight")).toEqual({});
  });
});

describe("screens model", () => {
  const files = {
    "screens/login.json": { id: "login", states: { error: {}, loading: {} } },
    "screens/home.json": { id: "home" },
  };
  const screens = { login: { states: { error: {}, loading: {} } }, home: {} };

  it("nests states under screens", () => {
    expect(screenRows(screens)).toEqual([
      { screen: "home", state: null },
      { screen: "login", state: null },
      { screen: "login", state: "error" },
      { screen: "login", state: "loading" },
    ]);
  });

  it("arrow keys step through the rows and stop at the ends", () => {
    const rows = screenRows(screens);
    expect(stepRow(rows, { screen: "login", state: null }, 1)).toEqual({ screen: "login", state: "error" });
    expect(stepRow(rows, { screen: "home", state: null }, -1)).toEqual({ screen: "home", state: null });
    expect(stepRow(rows, { screen: "login", state: "loading" }, 1)).toEqual({ screen: "login", state: "loading" });
    expect(stepRow(rows, { screen: null, state: null }, 1)).toEqual({ screen: "home", state: null });
  });

  it("thumbnail_key_changes_only_when_inputs_change", () => {
    const a = thumbnailKey({ files, screen: "login", state: null, assetRev: 0 });
    expect(thumbnailKey({ files: { ...files }, screen: "login", state: null, assetRev: 0 })).toBe(a);
    expect(thumbnailKey({ files, screen: "login", state: "error", assetRev: 0 })).not.toBe(a);
    expect(thumbnailKey({ files, screen: "login", state: null, assetRev: 1 })).not.toBe(a);
    const edited = { ...files, "tokens.json": { a: 1 } };
    expect(thumbnailKey({ files: edited, screen: "login", state: null, assetRev: 0 })).not.toBe(a);
    const homeEdit = { ...files, "screens/home.json": { id: "home", x: 1 } };
    expect(thumbnailKey({ files: homeEdit, screen: "login", state: null, assetRev: 0 })).toBe(a);
  });

  it("latest activity names the screen from nodes or files", () => {
    expect(latestActivityScreen([{ id: 1, time: 1, source: "disk", files: ["screens/login.json"], nodes: [] }])).toBe("login");
    expect(latestActivityScreen([{ id: 1, time: 1, source: "disk", files: [], nodes: [{ screen: "home", ids: ["a"] }] }])).toBe("home");
    expect(latestActivityScreen([])).toBeNull();
  });
});

describe("state added nodes", () => {
  afterEach(() => {
    currentLayout.value = null;
    document.body.innerHTML = "";
    resetStore();
  });

  const screen = {
    states: {
      empty: {
        overrides: [
          { target: "root", op: "add", node: { id: "banner", type: "frame", children: [{ id: "banner-text", type: "text" }] } },
          { target: "title", op: "set", set: { text: "x" } },
          { target: "footer", op: "remove" },
        ],
      },
    },
  };

  it("collects ids from add overrides and their descendants", () => {
    expect([...addedIds(screen, "empty")].sort()).toEqual(["banner", "banner-text"]);
    expect(addedIds(screen, "missing").size).toBe(0);
    expect(addedIds(screen, null).size).toBe(0);
    expect(addedIds(undefined, "empty").size).toBe(0);
  });

  it("marks ids a replace override introduces and leaves ids that exist in the base unmarked", () => {
    const replaced = {
      root: { id: "root", type: "frame", children: [{ id: "title", type: "text" }, { id: "footer", type: "frame", children: [{ id: "legal", type: "text" }] }] },
      states: {
        swap: {
          overrides: [
            { target: "footer", op: "replace", node: { id: "footer", type: "frame", children: [{ id: "legal", type: "text" }, { id: "cta", type: "frame", children: [{ id: "cta-label", type: "text" }] }] } },
          ],
        },
      },
    };
    expect([...addedIds(replaced, "swap")].sort()).toEqual(["cta", "cta-label"]);
  });

  it("layers_marks_state_added_nodes", () => {
    const withBanner = node("root", [node("title"), node("banner", [node("banner-text")])]);
    const base = { ...(project.value ?? {}) };
    project.value = {
      ...base,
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
    selection.value = { screen: "login", state: "empty", mode: null, device: null, node: null };
    currentLayout.value = {
      screen: "login",
      state: "empty",
      layout: { screen: "login", state: "empty", mode: "light", device: "d", width: 1, height: 1, root: withBanner },
    };
    const host = document.createElement("div");
    document.body.appendChild(host);
    render(h(Layers, {}), host);
    const added = [...host.querySelectorAll(".layer-row.state-added")].map((row) => row.getAttribute("data-testid"));
    expect(added).toEqual(["layer-banner", "layer-banner-text"]);
    const badge = host.querySelector('[data-testid="layer-banner"] .added-badge');
    expect(badge?.textContent).toBe("+");
    expect(host.querySelector('[data-testid="layer-title"] .added-badge')).toBeNull();
    selection.value = { screen: "login", state: null, mode: null, device: null, node: null };
    currentLayout.value = {
      screen: "login",
      state: null,
      layout: { screen: "login", state: null, mode: "light", device: "d", width: 1, height: 1, root: withBanner },
    };
    return Promise.resolve().then(() => {
      expect(host.querySelectorAll(".layer-row.state-added")).toHaveLength(0);
      render(null, host);
    });
  });
});

describe("scrolled out badge", () => {
  afterEach(() => {
    currentLayout.value = null;
    document.body.innerHTML = "";
    resetStore();
  });

  it("marks the topmost scrolled out node only and leaves its descendants and the nodes in view alone", () => {
    const late = { ...node("late", [{ ...node("late-label"), offscreen: true }]), offscreen: true };
    const shown = node("root", [node("row1"), late, { ...node("row9"), offscreen: true }]);
    selection.value = { screen: "login", state: null, mode: null, device: null, node: null };
    currentLayout.value = { screen: "login", state: null, layout: { screen: "login", state: null, mode: "light", device: "d", width: 1, height: 1, root: shown } };
    const host = document.createElement("div");
    document.body.appendChild(host);
    render(h(Layers, {}), host);
    const marked = [...host.querySelectorAll(".offscreen-badge")].map((badge) => badge.getAttribute("data-testid"));
    expect(marked).toEqual(["layer-offscreen-late", "layer-offscreen-row9"]);
    expect(host.querySelector('[data-testid="layer-offscreen-late"]')?.textContent).toContain("scrolled out");
    render(null, host);
  });
});
