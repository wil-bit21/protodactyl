import { describe, expect, it, vi } from "vitest";
import { createThumbCache } from "../../src/panels/thumbs";
import type { Renderer } from "../../src/renderer";

function stub(mode = "light") {
  const render = vi.fn((request: { scale?: number }) => {
    const side = Math.round(100 * (request.scale ?? 1));
    return { width: side, height: side, rgba: new Uint8ClampedArray(side * side * 4) };
  });
  return { render, layout: () => ({ mode }) } as unknown as Renderer & { render: typeof render };
}

describe("thumbnail cache", () => {
  it("renders at the asked scale, and at a quarter when none is asked", async () => {
    const target = stub();
    const cache = createThumbCache(() => target);
    expect((await cache.get("a", { screen: "a", state: null }))!.width).toBe(25);
    expect((await cache.get("a|0.5", { screen: "a", state: null, scale: 0.5 }))!.width).toBe(50);
  });

  it("names the backdrop of the mode the screen is drawn in", async () => {
    const light = await createThumbCache(() => stub("light")).get("a", { screen: "a", state: null });
    const dark = await createThumbCache(() => stub("Dark")).get("a", { screen: "a", state: null });
    expect(light!.backdrop).not.toBe(dark!.backdrop);
  });

  it("drops the oldest pictures when their bytes pass the limit", async () => {
    const target = stub();
    const one = 25 * 25 * 4;
    const cache = createThumbCache(() => target, 0.25, () => true, one * 2);
    for (const id of ["a", "b", "c"]) await cache.get(id, { screen: id, state: null });
    expect(cache.size()).toBe(2);
    expect(cache.bytes()).toBe(one * 2);
    await cache.get("c", { screen: "c", state: null });
    expect(target.render).toHaveBeenCalledTimes(3);
    await cache.get("a", { screen: "a", state: null });
    expect(target.render).toHaveBeenCalledTimes(4);
  });
});
