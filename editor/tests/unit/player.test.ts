import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Painter, type Op, type PlayFrame } from "../../src/panels/player";
import { parseTransition } from "../../src/panels/flows-model";
import { buildLink } from "../../src/panels/properties/interaction";

const IDENTITY: [number, number, number, number, number, number] = [1, 0, 0, 1, 0, 0];

function pen(calls: string[]) {
  let alpha = 1;
  const note = (name: string) => () => void calls.push(name);
  const target = {
    canvas: { width: 10, height: 10 },
    save: note("save"),
    restore: note("restore"),
    setTransform: () => undefined,
    transform: (...values: number[]) => void calls.push(`transform ${values.join(" ")}`),
    getTransform: () => ({ a: 1, b: 0, c: 0, d: 1, e: 0, f: 0 }),
    clearRect: () => undefined,
    beginPath: () => undefined,
    rect: () => undefined,
    roundRect: () => undefined,
    clip: note("clip"),
    fill: () => void calls.push(`fill ${target.fillStyle}`),
    stroke: note("stroke"),
    fillRect: () => void calls.push(`band ${target.globalCompositeOperation}`),
    drawImage: () => void calls.push(`draw ${alpha}`),
    putImageData: () => undefined,
    createLinearGradient: () => ({ addColorStop: () => undefined }),
    fillStyle: "",
    globalCompositeOperation: "source-over",
    get globalAlpha() {
      return alpha;
    },
    set globalAlpha(value: number) {
      alpha = value;
    },
  };
  return target;
}

const frame = (ops: Op[]): PlayFrame => ({ width: 10, height: 10, bezel: 0, corner: 0, active: false, ops });
const image = { width: 1, height: 1, rgba: new Uint8ClampedArray(4) };

describe("preview painter", () => {
  let calls: string[];
  beforeEach(() => {
    calls = [];
    vi.stubGlobal("ImageData", class {});
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockImplementation(() => pen(calls) as never);
  });
  afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  it("loads each picture once and draws it at the opacity of its group", () => {
    const load = vi.fn(() => image);
    const painter = new Painter(load);
    const layer: Op = { op: "layer", raster: 7, rect: [0, 0, 1, 1] };
    const ops: Op[] = [{ op: "group", matrix: IDENTITY, opacity: 0.5, clip: null, isolate: false, ops: [layer] }];
    painter.paint(pen(calls) as never, frame(ops), 1);
    painter.paint(pen(calls) as never, frame(ops), 1);
    expect(load).toHaveBeenCalledTimes(1);
    expect(calls.filter((call) => call.startsWith("draw"))).toEqual(["draw 0.5", "draw 0.5"]);
  });

  it("fades overlapping layers as one picture", () => {
    const painter = new Painter(() => image);
    const layer: Op = { op: "layer", raster: 1, rect: [0, 0, 1, 1] };
    painter.paint(pen(calls) as never, frame([{ op: "group", matrix: IDENTITY, opacity: 0.25, clip: null, isolate: false, ops: [layer, layer] }]), 1);
    expect(calls.filter((call) => call.startsWith("draw"))).toEqual(["draw 1", "draw 1", "draw 0.25"]);
  });

  it("keeps a sheen on the pixels of its own layer", () => {
    const painter = new Painter(() => image);
    const sheen: Op = { op: "sheen", rect: [0, 0, 5, 5], at: 0.5, ink: { r: 255, g: 255, b: 255, a: 0.5 } };
    painter.paint(pen(calls) as never, frame([{ op: "group", matrix: IDENTITY, opacity: 1, clip: null, isolate: true, ops: [sheen] }]), 1);
    expect(calls).toContain("band source-atop");
  });

  it("skips a picture the renderer no longer has", () => {
    const painter = new Painter(() => null);
    painter.paint(pen(calls) as never, frame([{ op: "layer", raster: 3, rect: [0, 0, 1, 1] }]), 1);
    expect(calls.some((call) => call.startsWith("draw"))).toBe(false);
  });
});

describe("transitions in flows", () => {
  it("reads the type, time, curve and direction", () => {
    expect(parseTransition({ type: "push", duration: 300, easing: "spring", direction: "up" })).toEqual({ type: "push", duration: 300, easing: "spring", direction: "up" });
    expect(parseTransition({ type: "smart", duration: 200, easing: [0.2, 0, 0, 1] })).toEqual({ type: "smart", duration: 200, easing: [0.2, 0, 0, 1] });
    expect(parseTransition({ type: "warp", duration: 200 })).toBeUndefined();
    expect(parseTransition({ type: "push" })).toBeUndefined();
  });

  const blank = { on: "tap", action: "navigate", to: "home", url: "", state: "", position: "", transition: "", duration: "", delay: "" };

  it("writes the curve and a direction only where the transition uses one", () => {
    const push = buildLink("a/b", { ...blank, transition: "push", easing: "spring", direction: "right" }, null) as Record<string, unknown>;
    expect(push.transition).toEqual({ type: "push", duration: 250, easing: "spring", direction: "right" });
    const fade = buildLink("a/b", { ...blank, transition: "dissolve", direction: "right" }, null) as Record<string, unknown>;
    expect(fade.transition).toEqual({ type: "dissolve", duration: 250 });
  });

  it("lets a state change carry a transition and keeps a custom curve", () => {
    const existing = { from: "a/b", on: "tap", action: "set-state", state: "on", transition: { type: "smart", duration: 200, easing: [0.1, 0, 0, 1] } };
    const link = buildLink("a/b", { ...blank, action: "set-state", state: "on", transition: "smart", duration: "400", easing: "custom" }, existing) as Record<string, unknown>;
    expect(link.transition).toEqual({ type: "smart", duration: 400, easing: [0.1, 0, 0, 1] });
  });
});
