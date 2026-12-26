import { readFileSync } from "node:fs";
import { join } from "node:path";
import { h, render } from "preact";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Annotations, Inspector, removeLabel } from "../../src/panels/Inspector";
import type { LayoutResult } from "../../src/panels/geometry";
import { currentLayout } from "../../src/panels/layout-state";
import { project, resetStore, selection } from "../../src/store";

const BASE = {
  projectRev: "p1",
  manifest: {},
  tokens: {},
  screens: {},
  components: {},
  flows: null,
  files: {},
  reports: [],
  imports: [],
  skipped: { reports: 0, imports: 0 },
};

function load(fileRevs: Record<string, string>) {
  project.value = { ...BASE, fileRevs };
}

const notes = [
  { target: "title", text: "one" },
  { target: "title", text: "two" },
  { target: "email", text: "three" },
];

describe("annotations", () => {
  beforeEach(() => {
    resetStore();
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("labels the single remove action with the count it removes", () => {
    expect(removeLabel(2)).toBe("Remove notes (2)");
    expect(removeLabel(1)).toBe("Remove note (1)");
    const host = document.createElement("div");
    render(h(Annotations, { screen: "login", node: "title", list: notes }), host);
    const buttons = host.querySelectorAll('[data-testid="annotation-remove"]');
    expect(buttons).toHaveLength(1);
    expect(buttons[0].textContent).toBe("Remove notes (2)");
    render(null, host);
  });

  it("refuses to post without a revision for the screen file", async () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);
    load({ "screens/home.json": "h1" });
    const host = document.createElement("div");
    document.body.appendChild(host);
    render(h(Annotations, { screen: "login", node: "title", list: notes }), host);
    await new Promise((resolve) => setTimeout(resolve, 20));
    (host.querySelector('[data-testid="annotation-remove"]') as HTMLElement).click();
    await vi.waitFor(() => expect(host.querySelector('[data-testid="annotation-error"]')).not.toBeNull());
    expect(fetchMock).not.toHaveBeenCalled();
    render(null, host);
    host.remove();
  });

  it("posts one op while a request is in flight and always sends a revision", async () => {
    let finish: (value: Response) => void = () => {};
    const fetchMock = vi.fn((url: string) => {
      if (String(url).startsWith("/api/project")) return Promise.resolve(new Response(JSON.stringify({ ...BASE, projectRev: "r2", fileRevs: { "screens/login.json": "f2" } })));
      return new Promise<Response>((resolve) => (finish = resolve));
    });
    vi.stubGlobal("fetch", fetchMock);
    load({ "screens/login.json": "f1", "screens/home.json": "h1" });
    const host = document.createElement("div");
    document.body.appendChild(host);
    render(h(Annotations, { screen: "login", node: "title", list: notes }), host);
    const remove = host.querySelector('[data-testid="annotation-remove"]') as HTMLElement;
    remove.click();
    remove.click();
    await vi.waitFor(() => expect(fetchMock).toHaveBeenCalledTimes(1));
    const body = JSON.parse((fetchMock.mock.calls[0] as unknown as [string, { body: string }])[1].body);
    expect(body.expectRev).toEqual({ file: "f1", path: "screens/login.json" });
    expect(body.ops).toEqual([{ op: "annotation.rm", screen: "login", target: "title" }]);
    finish(new Response(JSON.stringify({ ok: true, data: { projectRev: "r2", changed: [], fileRevs: {} } })));
    await vi.waitFor(() => expect((host.querySelector('[data-testid="annotation-remove"]') as HTMLButtonElement).disabled).toBe(false));
    render(null, host);
    host.remove();
  });

  it("two notes in quick succession both carry the revision the first one returned", async () => {
    const bodies: { expectRev: unknown }[] = [];
    let revision = 1;
    const fetchMock = vi.fn(async (url: string, init: { body: string }) => {
      if (String(url).startsWith("/api/project")) {
        return new Response(
          JSON.stringify({ ...BASE, projectRev: `p${revision}`, fileRevs: { "screens/login.json": `f${revision}`, "screens/home.json": "h1" } }),
        );
      }
      bodies.push(JSON.parse(init.body));
      revision += 1;
      return new Response(
        JSON.stringify({ ok: true, data: { projectRev: `p${revision}`, changed: ["screens/login.json"], fileRevs: { "screens/login.json": `f${revision}` } } }),
      );
    });
    vi.stubGlobal("fetch", fetchMock);
    load({ "screens/login.json": "f1", "screens/home.json": "h1" });
    const host = document.createElement("div");
    document.body.appendChild(host);
    render(h(Annotations, { screen: "login", node: "title", list: notes }), host);
    const input = host.querySelector('[data-testid="annotation-input"]') as HTMLInputElement;
    const add = host.querySelector('[data-testid="annotation-add"]') as HTMLButtonElement;
    for (const text of ["first", "second"]) {
      input.value = text;
      input.dispatchEvent(new Event("input", { bubbles: true }));
      await vi.waitFor(() => expect(add.disabled).toBe(false));
      add.click();
      await vi.waitFor(() => expect(bodies.length).toBe(text === "first" ? 1 : 2));
      await vi.waitFor(() => expect(input.value).toBe(""));
    }
    expect(bodies[0].expectRev).toEqual({ file: "f1", path: "screens/login.json" });
    expect(bodies[1].expectRev).toEqual({ file: "f2", path: "screens/login.json" });
    expect(host.querySelector('[data-testid="annotation-error"]')).toBeNull();
    render(null, host);
    host.remove();
  });
});

function fixture(name: string): LayoutResult {
  return JSON.parse(readFileSync(join(process.cwd(), "tests", "unit", "fixtures", `${name}.json`), "utf8")) as LayoutResult;
}

function show(layout: LayoutResult, node: string | null): { host: HTMLElement; text: (id: string) => string | null } {
  vi.stubGlobal("fetch", vi.fn(async () => new Response(JSON.stringify({ ok: false }), { status: 500 })));
  project.value = { ...BASE, files: { [`screens/${layout.screen}.json`]: { name: "Screen" } }, fileRevs: {} };
  selection.value = { screen: layout.screen, state: layout.state, mode: null, device: null, node };
  currentLayout.value = { screen: layout.screen, state: layout.state, layout };
  const host = document.createElement("div");
  document.body.appendChild(host);
  render(h(Inspector, {}), host);
  return {
    host,
    text: (id) => host.querySelector(`[data-testid="${id}"] .field-value`)?.textContent?.replace(/\s+/g, " ").trim() ?? null,
  };
}

describe("m10 inspector rows", () => {
  beforeEach(() => {
    resetStore();
  });

  afterEach(() => {
    currentLayout.value = null;
    document.body.innerHTML = "";
    vi.unstubAllGlobals();
  });

  it("inspector_shows_m10_fields", () => {
    const scrolled = show(fixture("inspect-scroll-scrolled"), "feed");
    expect(scrolled.text("inspector-scroll")).toBe("axis y · offset 120 of 426 · content 1076");
    expect(scrolled.text("inspector-safe-area")).toBeNull();
    render(null, scrolled.host);

    const header = show(fixture("inspect-scroll-scrolled"), "header");
    expect(header.text("inspector-safe-area")).toBe("top +59");
    expect(header.text("inspector-scroll")).toBeNull();
    render(null, header.host);

    const tabs = show(fixture("inspect-scroll-scrolled"), "tabs");
    expect(tabs.text("inspector-safe-area")).toBe("bottom +34");
    render(null, tabs.host);

    const icons = fixture("inspect-icons");
    const plain = show(icons, "i03");
    expect(plain.text("inspector-icon")).toBe("lucide:search");
    render(null, plain.host);
    const prefixed = show(icons, "prefixed");
    expect(prefixed.text("inspector-icon")).toBe("lucide:bell");
    render(null, prefixed.host);

    const images = fixture("inspect-images");
    const placeholder = show(images, "thumb");
    expect(placeholder.text("inspector-image")).toBe("placeholder thumb · photo · cover");
    render(null, placeholder.host);
    const contained = show(images, "hero");
    expect(contained.text("inspector-image")).toBe("placeholder hero · photo · contain");
    render(null, contained.host);
    const asset = show(images, "photo");
    expect(asset.text("inspector-image")).toBe("asset images/photo.png · contain");
    render(null, asset.host);

    const struck = show(images, "was");
    expect(struck.text("inspector-text")).toContain("line-through");
    render(null, struck.host);
    const underlined = show(images, "all");
    expect(underlined.text("inspector-text")).toContain("underline");
    render(null, underlined.host);
    const normal = show(images, "now");
    expect(normal.text("inspector-text")).not.toContain("underline");
    expect(normal.text("inspector-text")).not.toContain("line-through");
    render(null, normal.host);

    const screen = show(fixture("inspect-scroll-scrolled"), null);
    expect(screen.text("inspector-status-bar")).toBe("auto");
    render(null, screen.host);
  });

  it("shows the image row and a short fill label for a placeholder frame", () => {
    const images = fixture("inspect-images");
    const burger = show(images, "burger");
    expect(burger.text("inspector-image")).toBe("placeholder burger \u00b7 photo");
    expect(burger.text("inspector-fill")).toBe("placeholder \u00b7 photo");
    expect(burger.host.textContent).not.toContain("{\"placeholder\"");
    render(null, burger.host);
    const thumb = show(images, "thumb");
    expect(thumb.text("inspector-fill")).toBe("placeholder \u00b7 photo");
    render(null, thumb.host);
  });

  it("shows effects with their count and shadow token", () => {
    const layout = fixture("inspect-icons");
    const target = layout.root.children[0];
    target.resolved = {
      effects: [
        { dropShadow: { x: 0, y: 4, blur: 12, spread: 0, color: "#00000040" } },
        { dropShadow: { x: 0, y: 1, blur: 2, spread: 0, color: "#00000020" } },
      ],
    };
    target.tokens = { "effects[0]": "elevation.md" };
    const shown = show(layout, target.id);
    expect(shown.text("inspector-effects")).toBe("drop-shadow ×2 · elevation.md");
    render(null, shown.host);
  });
});
