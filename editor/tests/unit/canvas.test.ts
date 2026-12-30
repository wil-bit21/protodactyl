import { h, render } from "preact";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fitBeside, fitView, handleFrame, frameOffset, hitTest, outlineRect, resizeBox, toLogical, spacingLines, stepZoom, zoomAbout, MAX_ZOOM, MIN_ZOOM, type LayoutNode } from "../../src/panels/geometry";
import { ScreenCanvas } from "../../src/panels/Canvas";
import type { Renderer } from "../../src/renderer";
import { rendererRev } from "../../src/session";
import { openScreen, project, resetStore, select, selection } from "../../src/store";
import { activeTool, deviceFrame, resetTools } from "../../src/tools/tool-state";

function node(id: string, box: [number, number, number, number], children: LayoutNode[] = []): LayoutNode {
  return { id, type: "frame", box, size: { w: "fill", h: "fill" }, resolved: {}, tokens: {}, children };
}

describe("hit testing", () => {
  const tree = node("root", [0, 0, 400, 800], [
    node("card", [20, 20, 360, 200], [node("title", [30, 30, 100, 24]), node("body", [30, 60, 300, 100])]),
    node("footer", [0, 700, 400, 100]),
  ]);

  it("hit_test_picks_deepest_box", () => {
    expect(hitTest(tree, 40, 40)?.id).toBe("title");
    expect(hitTest(tree, 40, 100)?.id).toBe("body");
    expect(hitTest(tree, 350, 30)?.id).toBe("card");
    expect(hitTest(tree, 10, 400)?.id).toBe("root");
    expect(hitTest(tree, 10, 750)?.id).toBe("footer");
  });

  it("returns null outside the root and prefers the later sibling on overlap", () => {
    expect(hitTest(tree, 500, 10)).toBeNull();
    const overlap = node("root", [0, 0, 100, 100], [node("a", [0, 0, 60, 60]), node("b", [30, 30, 60, 60])]);
    expect(hitTest(overlap, 40, 40)?.id).toBe("b");
  });
});

describe("spacing", () => {
  it("spacing_lines_between_boxes", () => {
    const lines = spacingLines([0, 0, 100, 40], [0, 56, 100, 40]);
    expect(lines).toHaveLength(1);
    expect(lines[0]).toMatchObject({ x1: 50, x2: 50, y1: 40, y2: 56, distance: 16, label: "16" });
    const sideways = spacingLines([0, 0, 40, 40], [60, 0, 40, 40]);
    expect(sideways).toHaveLength(1);
    expect(sideways[0]).toMatchObject({ y1: 20, y2: 20, x1: 40, x2: 60, distance: 20 });
  });

  it("measures all four sides when one box contains the other", () => {
    const lines = spacingLines([0, 0, 200, 100], [20, 10, 100, 40]);
    expect(lines.map((line) => line.distance).sort((a, b) => a - b)).toEqual([10, 20, 50, 80]);
  });

  it("gives both axes for diagonal boxes and nothing for partial overlap", () => {
    const lines = spacingLines([0, 0, 10, 10], [30, 50, 10, 10]);
    expect(lines.map((line) => line.distance).sort((a, b) => a - b)).toEqual([20, 40]);
    expect(spacingLines([0, 0, 50, 50], [25, 25, 50, 50])).toEqual([]);
  });

  it("formats fractional distances", () => {
    expect(spacingLines([0, 0, 10, 10], [0, 20.25, 10, 10])[0].label).toBe("10.3");
  });
});

describe("zoom", () => {
  it("zoom_keeps_point_under_cursor", () => {
    const view = { zoom: 1, panX: 40, panY: 10 };
    const cursor = { x: 300, y: 200 };
    const before = { x: (cursor.x - view.panX) / view.zoom, y: (cursor.y - view.panY) / view.zoom };
    const next = zoomAbout(view, 2.5, cursor.x, cursor.y);
    expect(next.zoom).toBe(2.5);
    expect((cursor.x - next.panX) / next.zoom).toBeCloseTo(before.x);
    expect((cursor.y - next.panY) / next.zoom).toBeCloseTo(before.y);
  });

  it("clamps between 10 and 800 percent", () => {
    expect(zoomAbout({ zoom: 1, panX: 0, panY: 0 }, 50, 0, 0).zoom).toBe(MAX_ZOOM);
    expect(zoomAbout({ zoom: 1, panX: 0, panY: 0 }, 0.001, 0, 0).zoom).toBe(MIN_ZOOM);
    expect(MIN_ZOOM).toBe(0.1);
    expect(MAX_ZOOM).toBe(8);
    expect(stepZoom(8, 1)).toBe(8);
    expect(stepZoom(1, 1)).toBeGreaterThan(1);
    expect(stepZoom(1, -1)).toBeLessThan(1);
  });

  it("fits content in the viewport and centres it", () => {
    const view = fitView(400, 800, 1000, 600, 20);
    expect(view.zoom).toBeCloseTo(560 / 800);
    expect(view.panX).toBeCloseTo((1000 - 400 * view.zoom) / 2);
    expect(view.panY).toBeCloseTo(20);
  });

  it("moves a tall screen below the toolbar and leaves a wide one where it was", () => {
    const bar = { right: 400, bottom: 46 };
    const tall = fitBeside(393, 852, 860, 820, bar);
    expect(tall.panY).toBeGreaterThanOrEqual(bar.bottom + 16);
    expect(tall.panY + 852 * tall.zoom).toBeLessThanOrEqual(820 - 16 + 0.01);
    expect(fitBeside(1440, 900, 860, 820, bar)).toEqual(fitView(1440, 900, 860, 820));
    expect(fitBeside(393, 852, 1600, 820, bar)).toEqual(fitView(393, 852, 1600, 820));
  });
});

describe("resize handles", () => {
  it("move outwards on a thin layer so that its middle can still be dragged", () => {
    expect(handleFrame({ x: 10, y: 50, width: 200, height: 6 })).toEqual({ x: 10, y: 44, width: 200, height: 18 });
    expect(handleFrame({ x: 10, y: 50, width: 200, height: 40 })).toEqual({ x: 10, y: 50, width: 200, height: 40 });
  });
});

describe("coordinates under offset, zoom and dpr", () => {
  const bezel = 14;
  const dpr = 2;
  const layoutWidth = 412;
  const imageWidth = (layoutWidth + bezel * 2) * dpr;

  it("derives the frame offset from the image, the density and the layout width", () => {
    expect(frameOffset(imageWidth, dpr, layoutWidth)).toBe(bezel);
    expect(frameOffset(layoutWidth * dpr, dpr, layoutWidth)).toBe(0);
  });

  it("maps client points to layout points and back to the same outline", () => {
    const view = { zoom: 1.5, panX: 40, panY: 20 };
    const origin = { left: 240, top: 36 };
    const offset = frameOffset(imageWidth, dpr, layoutWidth);
    const box: [number, number, number, number] = [24, 72, 364, 112];
    const rect = outlineRect(view, offset, box);
    expect(rect).toEqual({ x: 40 + (24 + 14) * 1.5, y: 20 + (72 + 14) * 1.5, width: 364 * 1.5, height: 112 * 1.5 });
    const point = toLogical(view, origin, { clientX: origin.left + rect.x, clientY: origin.top + rect.y }, offset);
    expect(point.x).toBeCloseTo(24);
    expect(point.y).toBeCloseTo(72);
    const centre = toLogical(view, origin, { clientX: origin.left + rect.x + rect.width / 2, clientY: origin.top + rect.y + rect.height / 2 }, offset);
    expect(centre.x).toBeCloseTo(24 + 182);
    expect(centre.y).toBeCloseTo(72 + 56);
  });
});

describe("canvas does not re-render on zoom and pan", () => {
  beforeEach(() => {
    resetStore();
    resetTools();
    rendererRev.value = null;
    vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} unobserve() {} });
    vi.stubGlobal(
      "ImageData",
      class {
        constructor(
          public data: Uint8ClampedArray,
          public width: number,
          public height: number,
        ) {}
      },
    );
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(1000);
    vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(600);
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({
      putImageData: vi.fn(),
      clearRect: vi.fn(),
      scale: vi.fn(),
      fillRect: vi.fn(),
    } as unknown as CanvasRenderingContext2D);
  });

  afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  it("zoom and pan transform the image without calling render", async () => {
    const layout = { screen: "login", state: null, mode: "light", device: "pixel-8", width: 412, height: 915, root: node("root", [0, 0, 412, 915]) };
    const renderer = {
      render: vi.fn(() => ({ width: 412, height: 915, rgba: new Uint8ClampedArray(4) })),
      layout: vi.fn(() => layout),
      sync: vi.fn(),
      refreshAsset: vi.fn(),
      ready: () => true,
    } as unknown as Renderer;
    project.value = { projectRev: "r1", manifest: {}, tokens: {}, screens: { login: {} }, components: {}, flows: null, files: {}, reports: [], imports: [], skipped: { reports: 0, imports: 0 } };
    openScreen("login");
    rendererRev.value = "r1";
    const host = document.createElement("div");
    document.body.appendChild(host);
    render(h(ScreenCanvas, { renderer }), host);
    await vi.waitFor(() => expect(renderer.render).toHaveBeenCalledTimes(1));
    const viewport = host.querySelector('[data-testid="canvas-viewport"]') as HTMLElement;
    const stage = host.querySelector('[data-testid="canvas-stage"]') as HTMLElement;
    await new Promise((resolve) => setTimeout(resolve, 50));
    const zoomOf = () => Number(stage.getAttribute("data-zoom"));
    expect(zoomOf()).toBeCloseTo(fitView(412, 915, 1000, 600).zoom, 3);
    for (let i = 0; i < 5; i += 1) {
      viewport.dispatchEvent(new WheelEvent("wheel", { ctrlKey: true, deltaY: -100, clientX: 100, clientY: 100, bubbles: true, cancelable: true }));
    }
    await vi.waitFor(() => expect(zoomOf()).toBeGreaterThan(1.5));
    const zoomed = stage.style.transform;
    viewport.dispatchEvent(new WheelEvent("wheel", { deltaX: 10, deltaY: 20, bubbles: true, cancelable: true }));
    await vi.waitFor(() => expect(stage.style.transform).not.toBe(zoomed));
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "+" }));
    await vi.waitFor(() => expect(zoomOf()).toBeGreaterThan(2));
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "1" }));
    await vi.waitFor(() => expect(zoomOf()).toBe(1));
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "0" }));
    await vi.waitFor(() => expect(zoomOf()).toBeCloseTo(fitView(412, 915, 1000, 600).zoom, 3));
    expect(renderer.render).toHaveBeenCalledTimes(1);
    expect(renderer.layout).toHaveBeenCalledTimes(1);
    expect(selection.value.screen).toBe("login");
    render(null, host);
    host.remove();
  });

  it("refits to the new image after the frame or device changes", async () => {
    const root = node("root", [0, 0, 412, 915]);
    const layout = { screen: "login", state: null, mode: "light", device: "pixel-8", width: 412, height: 915, root };
    const renderer = {
      render: vi.fn((request: { frame?: boolean }) =>
        request.frame ? { width: 440, height: 943, rgba: new Uint8ClampedArray(4) } : { width: 412, height: 915, rgba: new Uint8ClampedArray(4) },
      ),
      layout: vi.fn(() => layout),
      sync: vi.fn(),
      refreshAsset: vi.fn(),
      ready: () => true,
    } as unknown as Renderer;
    project.value = { projectRev: "r1", manifest: {}, tokens: {}, screens: { login: {} }, components: {}, flows: null, files: {}, reports: [], imports: [], skipped: { reports: 0, imports: 0 } };
    openScreen("login");
    rendererRev.value = "r1";
    const host = document.createElement("div");
    document.body.appendChild(host);
    render(h(ScreenCanvas, { renderer }), host);
    const stage = host.querySelector('[data-testid="canvas-stage"]') as HTMLElement;
    const zoomOf = () => Number(stage.getAttribute("data-zoom"));
    await vi.waitFor(() => expect(zoomOf()).toBeCloseTo(fitView(440, 943, 1000, 600).zoom, 3));
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "F", shiftKey: true }));
    await vi.waitFor(() => expect(zoomOf()).toBeCloseTo(fitView(412, 915, 1000, 600).zoom, 3));
    select({ device: "iphone-15" });
    layout.width = 390;
    layout.height = 844;
    renderer.render = vi.fn(() => ({ width: 390, height: 844, rgba: new Uint8ClampedArray(4) })) as unknown as Renderer["render"];
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "F", shiftKey: true }));
    await vi.waitFor(() => expect(zoomOf()).toBeCloseTo(fitView(390, 844, 1000, 600).zoom, 3));
    render(null, host);
    host.remove();
  });

  it("ignores key repeats and modified keys", async () => {
    const layout = { screen: "login", state: null, mode: "light", device: "pixel-8", width: 412, height: 915, root: node("root", [0, 0, 412, 915]) };
    const renderer = {
      render: vi.fn(() => ({ width: 412, height: 915, rgba: new Uint8ClampedArray(4) })),
      layout: vi.fn(() => layout),
      sync: vi.fn(),
      refreshAsset: vi.fn(),
      ready: () => true,
    } as unknown as Renderer;
    project.value = { projectRev: "r1", manifest: {}, tokens: {}, screens: { login: {} }, components: {}, flows: null, files: {}, reports: [], imports: [], skipped: { reports: 0, imports: 0 } };
    openScreen("login");
    rendererRev.value = "r1";
    const host = document.createElement("div");
    document.body.appendChild(host);
    render(h(ScreenCanvas, { renderer }), host);
    await vi.waitFor(() => expect(renderer.render).toHaveBeenCalledTimes(1));
    await new Promise((resolve) => setTimeout(resolve, 50));
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "F", shiftKey: true, repeat: true }));
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "F", shiftKey: true, altKey: true }));
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "F", shiftKey: true, ctrlKey: true }));
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(renderer.render).toHaveBeenCalledTimes(1);
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "F", shiftKey: true }));
    await vi.waitFor(() => expect(renderer.render).toHaveBeenCalledTimes(2));
    render(null, host);
    host.remove();
  });
});

describe("resize handles", () => {
  const box: [number, number, number, number] = [100, 100, 200, 100];

  it("resizes from each side and corner", () => {
    expect(resizeBox("e", box, 20, 5, false)).toEqual([100, 100, 220, 100]);
    expect(resizeBox("w", box, 20, 5, false)).toEqual([120, 100, 180, 100]);
    expect(resizeBox("s", box, 20, 5, false)).toEqual([100, 100, 200, 105]);
    expect(resizeBox("n", box, 20, 5, false)).toEqual([100, 105, 200, 95]);
    expect(resizeBox("se", box, 20, 10, false)).toEqual([100, 100, 220, 110]);
    expect(resizeBox("nw", box, 20, 10, false)).toEqual([120, 110, 180, 90]);
    expect(resizeBox("ne", box, 20, 10, false)).toEqual([100, 110, 220, 90]);
    expect(resizeBox("sw", box, 20, 10, false)).toEqual([120, 100, 180, 110]);
  });

  it("keeps the aspect ratio with Shift", () => {
    expect(resizeBox("e", box, 40, 0, true)).toEqual([100, 100, 240, 120]);
    expect(resizeBox("s", box, 0, 50, true)).toEqual([100, 100, 300, 150]);
    const corner = resizeBox("se", box, 40, 5, true);
    expect(corner[2] / corner[3]).toBeCloseTo(2);
    const anchored = resizeBox("nw", box, -40, -5, true);
    expect(anchored[0] + anchored[2]).toBeCloseTo(300);
    expect(anchored[1] + anchored[3]).toBeCloseTo(200);
  });

  it("never goes below one pixel and keeps the far edge fixed", () => {
    expect(resizeBox("e", box, -500, 0, false)).toEqual([100, 100, 1, 100]);
    expect(resizeBox("w", box, 500, 0, false)).toEqual([299, 100, 1, 100]);
  });
});

describe("tool keys on the canvas", () => {
  beforeEach(() => {
    resetStore();
    resetTools();
    rendererRev.value = null;
    vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} unobserve() {} });
    vi.stubGlobal("ImageData", class { constructor(public data: Uint8ClampedArray, public width: number, public height: number) {} });
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(1000);
    vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(600);
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({ putImageData: vi.fn(), clearRect: vi.fn(), scale: vi.fn(), fillRect: vi.fn() } as unknown as CanvasRenderingContext2D);
  });

  afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  function fakeRenderer(): Renderer {
    const layout = { screen: "login", state: null, mode: "light", device: "pixel-8", width: 412, height: 915, root: node("root", [0, 0, 412, 915]) };
    return {
      render: vi.fn(() => ({ width: 412, height: 915, rgba: new Uint8ClampedArray(4) })),
      layout: vi.fn(() => layout),
      sync: vi.fn(),
      refreshAsset: vi.fn(),
      ready: () => true,
    } as unknown as Renderer;
  }

  function open(state: string | null, editing = true) {
    project.value = { projectRev: "r1", manifest: {}, tokens: {}, screens: { login: {} }, components: {}, flows: null, files: {}, reports: [], imports: [], skipped: { reports: 0, imports: 0 } };
    openScreen("login");
    select({ state });
    rendererRev.value = "r1";
    const host = document.createElement("div");
    document.body.appendChild(host);
    render(h(ScreenCanvas, { renderer: fakeRenderer(), editing }), host);
    return host;
  }

  it("F picks the frame tool and Shift+F toggles the device frame", async () => {
    const host = open(null);
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "f" }));
    await vi.waitFor(() => expect(activeTool.value).toBe("frame"));
    expect(deviceFrame.value).toBe(true);
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "F", shiftKey: true }));
    await vi.waitFor(() => expect(deviceFrame.value).toBe(false));
    expect(activeTool.value).toBe("frame");
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "v" }));
    await vi.waitFor(() => expect(activeTool.value).toBe("select"));
    render(null, host);
    host.remove();
  });

  it("tells a person why a tool is not available while a state is open", async () => {
    const host = open("error");
    await vi.waitFor(() => expect(host.querySelector('[data-testid="tool-rect"]')).not.toBeNull());
    const rect = host.querySelector('[data-testid="tool-rect"]') as HTMLButtonElement;
    expect(rect.title).toContain("not available here");
    render(null, host);
    host.remove();
  });

  it("has no tools and no tool keys when editing is off", async () => {
    const host = open(null, false);
    await vi.waitFor(() => expect(host.querySelector('[data-testid="frame-toggle"]')).not.toBeNull());
    expect(host.querySelector('[data-testid="tool-rect"]')).toBeNull();
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "r" }));
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(activeTool.value).toBe("select");
    render(null, host);
    host.remove();
  });
});
