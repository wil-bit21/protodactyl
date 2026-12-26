import { h, render } from "preact";
import { act } from "preact/test-utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Project } from "../../src/api";
import { ScreenCanvas } from "../../src/panels/Canvas";
import type { LayoutNode } from "../../src/panels/geometry";
import { nodeAt, parseWarning } from "../../src/panels/RenderWarnings";
import { createRenderer, type Renderer, type WasmModule } from "../../src/renderer";
import { rendererRev } from "../../src/session";
import { openScreen, project, resetStore, selection } from "../../src/store";
import { resetTools } from "../../src/tools/tool-state";

const MESSAGE = 'dish-ramen asks for "photo:zzz/ramen", which does not name a bundled photo, so nothing is drawn';
const HINT = "write photo:<id> or photo:<category>; categories: food, people";
const WARNING = `UNKNOWN_PHOTO at home/dish-ramen: ${MESSAGE}; ${HINT}`;
const node = (id: string, children: LayoutNode[] = []): LayoutNode => ({ id, type: "frame", box: [0, 0, 100, 100], size: { w: 100, h: 100 }, resolved: {}, tokens: {}, children });
const tree = node("root", [node("dish-ramen"), node("card", [node("card.photo")])]);

let host: HTMLElement;
let warnings: string[] = [];
const find = (testid: string) => host.querySelector<HTMLElement>(`[data-testid="${testid}"]`);

function fake(extra: Partial<Renderer> = {}): Renderer {
  return {
    layout: () => ({ screen: "home", state: null, mode: null, device: "iphone-15", width: 100, height: 100, root: tree }),
    render: () => ({ width: 100, height: 100, rgba: new Uint8ClampedArray(40000) }),
    warnings: () => warnings,
    ready: () => true,
    ...extra,
  } as unknown as Renderer;
}

async function show(renderer: Renderer): Promise<void> {
  await act(() => {
    render(h(ScreenCanvas, { renderer }), host);
  });
}

beforeEach(() => {
  resetStore();
  resetTools();
  warnings = [WARNING];
  vi.stubGlobal("ImageData", class { constructor(public data: Uint8ClampedArray, public width: number, public height: number) {} });
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} unobserve() {} });
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(new Proxy({}, { get: () => () => undefined, set: () => true }) as unknown as never);
  project.value = { manifest: { defaultDevice: "iphone-15" }, tokens: {}, screens: { home: { id: "home" } }, components: {}, files: {}, reports: [], imports: [] } as unknown as Project;
  openScreen("home");
  rendererRev.value = "r1";
  host = document.createElement("div");
  document.body.appendChild(host);
});

afterEach(() => {
  render(null, host);
  host.remove();
  rendererRev.value = null;
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe("what the renderer warned of", () => {
  it("reads the place, the message and the hint of a warning", () => {
    expect(parseWarning(WARNING)).toEqual({ code: "UNKNOWN_PHOTO", at: "home/dish-ramen", message: MESSAGE, hint: HINT });
    expect(parseWarning("something odd")).toEqual({ code: null, at: null, message: "something odd", hint: null });
  });

  it("finds the drawn node a warning is about, inside an instance too", () => {
    expect(nodeAt(tree, "home/dish-ramen")).toBe("dish-ramen");
    expect(nodeAt(tree, "dish-ramen.src")).toBe("dish-ramen");
    expect(nodeAt(tree, "home/card.photo")).toBe("card.photo");
    expect(nodeAt(tree, "card.photo.fill.src")).toBe("card.photo");
    expect(nodeAt(tree, "gone.src")).toBeNull();
    expect(nodeAt(null, "dish-ramen.src")).toBeNull();
  });

  it("passes the warnings of the last render on", async () => {
    class Session {
      update() {}
      add_asset() {}
      missing_assets() {
        return [];
      }
      warnings() {
        return [WARNING];
      }
    }
    const renderer = createRenderer({ load: async () => ({ Session, init: async () => {} }) as unknown as WasmModule, fetchAsset: async () => new Uint8Array() });
    expect(renderer.warnings!()).toEqual([]);
    await renderer.sync({}, "r1");
    expect(renderer.warnings!()).toEqual([WARNING]);
  });
});

describe("the warnings on the canvas", () => {
  it("shows each one beside the drawing and selects its node", async () => {
    await show(fake());
    const row = find("render-warnings")!;
    expect(row.getAttribute("role")).toBe("status");
    expect(row.textContent).toContain(MESSAGE);
    expect(row.textContent).toContain(HINT);
    await act(() => find("render-warning-select-dish-ramen")!.click());
    expect(selection.value.node).toBe("dish-ramen");
  });

  it("folds to one line, and opens again when the warnings change", async () => {
    await show(fake());
    const toggle = () => find("render-warnings-toggle")!;
    expect(toggle().textContent).toBe("1 warning");
    expect(toggle().getAttribute("aria-expanded")).toBe("true");
    await act(() => toggle().click());
    expect(toggle().getAttribute("aria-expanded")).toBe("false");
    expect(find("render-warnings")!.textContent).toBe("1 warning");
    await act(() => {
      rendererRev.value = "r2";
    });
    expect(toggle().getAttribute("aria-expanded")).toBe("false");
    warnings = [WARNING, WARNING.replaceAll("dish-ramen", "card")];
    await act(() => {
      rendererRev.value = "r3";
    });
    expect(toggle().textContent).toBe("2 warnings");
    expect(find("render-warnings")!.textContent).toContain(MESSAGE);
  });

  it("goes away when the next render has none", async () => {
    await show(fake());
    warnings = [];
    await act(() => {
      rendererRev.value = "r2";
    });
    expect(find("render-warnings")).toBeNull();
  });

  it("shows nothing for a renderer that cannot tell", async () => {
    await show(fake({ warnings: undefined }));
    expect(find("render-warnings")).toBeNull();
  });
});
