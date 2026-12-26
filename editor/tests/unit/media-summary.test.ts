import { describe, expect, it } from "vitest";
import { iconSummary, imageSummary } from "../../src/panels/Inspector";
import type { LayoutNode } from "../../src/panels/geometry";

function node(type: string, extra: Partial<LayoutNode>): LayoutNode {
  return { id: "n", type, box: [0, 0, 10, 10], size: { w: 10, h: 10 }, resolved: {}, tokens: {}, children: [], ...extra };
}

describe("the image read-out matches the forms", () => {
  it("shows fit only on an image node", () => {
    expect(imageSummary(node("image", { src: "images/hero.png", fit: "contain" }))).toBe("asset images/hero.png \u00b7 contain");
    expect(imageSummary(node("image", { src: "images/hero.png" }))).toBe("asset images/hero.png \u00b7 cover");
    expect(imageSummary(node("image", { placeholder: { seed: "ramen", style: "photo" }, src: "placeholder:ramen" }))).toBe("placeholder ramen \u00b7 photo \u00b7 cover");
    expect(imageSummary(node("frame", { placeholder: { seed: "burger", style: "avatar" } }))).toBe("placeholder burger \u00b7 avatar");
    expect(imageSummary(node("frame", { src: "images/hero.png" }))).toBe("asset images/hero.png");
  });

  it("calls a photo source a bundled photo and never an asset", () => {
    expect(imageSummary(node("image", { src: "photo:food/ramen", fit: "fill" }))).toBe("bundled photo photo:food/ramen \u00b7 fill");
    expect(imageSummary(node("image", { src: "photo:p-1234" }))).toBe("bundled photo photo:p-1234 \u00b7 cover");
  });

  it("shows an icon name with its set and an asset path as it is", () => {
    expect(iconSummary("search")).toBe("lucide:search");
    expect(iconSummary("icons/bag.svg")).toBe("icons/bag.svg");
  });
});
