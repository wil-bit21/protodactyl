import { describe, expect, it } from "vitest";
import { anchorOf, anchorValue, clampResize, roundFor } from "../../src/tools/axis";

describe("anchors", () => {
  it("reads the horizontal and vertical constraint names", () => {
    expect(anchorOf({}, "x")).toBe("start");
    expect(anchorOf({}, "y")).toBe("start");
    const read = (h: string, v: string) => [anchorOf({ constraints: { h, v } }, "x"), anchorOf({ constraints: { h, v } }, "y")];
    expect(read("left", "top")).toEqual(["start", "start"]);
    expect(read("right", "bottom")).toEqual(["end", "end"]);
    expect(read("left-right", "top-bottom")).toEqual(["stretch", "stretch"]);
    expect(read("center", "center")).toEqual(["center", "center"]);
    expect(read("scale", "scale")).toEqual(["scale", "scale"]);
  });

  it("gives the position value that places a box, per anchor", () => {
    expect(anchorValue("start", 20, 30, 400)).toBe(20);
    expect(anchorValue("end", 20, 30, 400)).toBe(350);
    expect(anchorValue("stretch", 20, 30, 400)).toBe(20);
    expect(anchorValue("center", 20, 30, 400)).toBe(-165);
    expect(anchorValue("scale", 20, 30, 400)).toBe(5);
  });

  it("rounds scale to two decimals and the rest to integers", () => {
    expect(roundFor("start", 10.6)).toBe(11);
    expect(roundFor("scale", 10.126)).toBe(10.13);
  });
});

describe("resize limits", () => {
  const from: [number, number, number, number] = [100, 100, 200, 100];

  it("clamps the size and keeps the opposite edge where it was", () => {
    expect(clampResize("e", from, [100, 100, 20, 100], { minW: 50 })).toEqual([100, 100, 50, 100]);
    expect(clampResize("w", from, [280, 100, 20, 100], { minW: 50 })).toEqual([250, 100, 50, 100]);
    expect(clampResize("w", from, [50, 100, 250, 100], { maxW: 220 })).toEqual([80, 100, 220, 100]);
    expect(clampResize("n", from, [100, 190, 200, 10], { minH: 40 })).toEqual([100, 160, 200, 40]);
    expect(clampResize("s", from, [100, 100, 200, 500], { maxH: 300 })).toEqual([100, 100, 200, 300]);
  });

  it("leaves a size inside the limits, and nodes without limits, alone", () => {
    expect(clampResize("se", from, [100, 100, 150, 120], { minW: 50, maxW: 400, minH: 10, maxH: 400 })).toEqual([100, 100, 150, 120]);
    expect(clampResize("se", from, [100, 100, 1, 1], {})).toEqual([100, 100, 1, 1]);
  });
});
