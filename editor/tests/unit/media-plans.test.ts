import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import {
  CHANGED_BY_ANOTHER,
  changeFillKind,
  planOf,
  seedFor,
  setAssetPath,
  setPaintKey,
  setPlaceholderSeed,
  setSource,
  switchSourceToPlaceholder,
  unsetPaintKey,
  type ChangeSpec,
  type EditTarget,
} from "../../src/edit-target";
import { IMAGE_FITS, PLACEHOLDER_STYLES, SOURCE_PHOTO_PREFIX, SOURCE_PLACEHOLDER_PREFIX } from "../../src/panels/properties/choices";
import type { View } from "../../src/ops";

const target: EditTarget = { screen: "login", node: "card", state: null };

const viewOf = (node: Record<string, unknown> | null): View => ({ file: () => null, node: () => node });

function plan(spec: ChangeSpec, node: Record<string, unknown> | null) {
  return planOf(target, spec, undefined, "x")(viewOf(node));
}

const later = (spec: ChangeSpec) => (node: Record<string, unknown> | null) => planOf(target, spec, undefined, "x")(viewOf(node));

const setOp = (set: Record<string, unknown>) => ({ op: "node.set", screen: "login", id: "card", set });
const unsetOp = (keys: string[]) => ({ op: "node.unset", screen: "login", id: "card", keys });

function modelEnum(name: string): string[] {
  const source = readFileSync(join(process.cwd(), "..", "crates", "protodactyl-model", "src", "value.rs"), "utf8");
  const match = new RegExp(`#\\[serde\\(rename_all = "lowercase"\\)\\]\\s*pub enum ${name} \\{([^}]*)\\}`).exec(source);
  if (!match) throw new Error(`no enum ${name}`);
  return match[1]
    .replace(/#\[[^\]]*\]/g, "")
    .split(",")
    .map((entry) => entry.trim().toLowerCase())
    .filter(Boolean);
}

function modelConstant(name: string): string {
  const source = readFileSync(join(process.cwd(), "..", "crates", "protodactyl-model", "src", "assets.rs"), "utf8");
  const match = new RegExp(`pub const ${name}: &str = "([^"]*)";`).exec(source);
  if (!match) throw new Error(`no constant ${name}`);
  return match[1];
}

describe("the media choices follow the model", () => {
  it("lists every ImageFit value of value.rs", () => {
    expect(IMAGE_FITS.map(([value]) => value)).toEqual(modelEnum("ImageFit"));
  });

  it("lists every PlaceholderStyle value of value.rs", () => {
    expect(PLACEHOLDER_STYLES.map(([value]) => value)).toEqual(modelEnum("PlaceholderStyle"));
  });

  it("uses the placeholder prefix of assets.rs", () => {
    expect(SOURCE_PLACEHOLDER_PREFIX).toBe(modelConstant("PLACEHOLDER_PREFIX"));
    expect(SOURCE_PHOTO_PREFIX).toBe("photo:");
  });
});

describe("the seed of a new placeholder", () => {
  it("comes from the name, lower case and joined by dashes, else from the id", () => {
    expect(seedFor({ id: "card", name: "Burger Card" })).toBe("burger-card");
    expect(seedFor({ id: "card", name: "  Hero / photo #2 " })).toBe("hero-photo-2");
    expect(seedFor({ id: "card" })).toBe("card");
    expect(seedFor({ id: "card", name: "!!!" })).toBe("card");
    expect(seedFor({ id: "card", name: "" })).toBe("card");
  });

  it("is never longer than the model allows", () => {
    expect(seedFor({ id: "card", name: "a".repeat(100) })).toHaveLength(64);
    expect(seedFor({ id: "b".repeat(80) })).toHaveLength(64);
  });
});

describe("choosing a fill kind that holds media", () => {
  const gradient = { type: "linear", angle: 45, stops: [{ at: 0, color: "#111111" }, { at: 1, color: "#222222" }] };

  it("colour to placeholder writes a valid placeholder paint with the seed from the name or id", () => {
    expect(plan(changeFillKind("placeholder"), { id: "card", fill: "#FF0000" })).toMatchObject({
      batch: [setOp({ fill: { type: "placeholder", seed: "card" } })],
      label: "change fill of card",
    });
    expect(plan(changeFillKind("placeholder"), { id: "card", name: "Burger Card", fill: "#FF0000" })).toMatchObject({
      batch: [setOp({ fill: { type: "placeholder", seed: "burger-card" } })],
    });
    expect(plan(changeFillKind("placeholder"), { id: "card" })).toMatchObject({ batch: [setOp({ fill: { type: "placeholder", seed: "card" } })] });
    expect(plan(changeFillKind("placeholder"), { id: "card", fill: gradient })).toMatchObject({ batch: [setOp({ fill: { type: "placeholder", seed: "card" } })] });
  });

  it("placeholder to image keeps the seed in the source and leaves fit to its default", () => {
    expect(plan(changeFillKind("image"), { id: "card", fill: { type: "placeholder", seed: "ramen", style: "avatar" } })).toMatchObject({
      batch: [setOp({ fill: { type: "image", src: "placeholder:ramen" } })],
    });
    expect(plan(changeFillKind("image"), { id: "card", fill: "#FF0000" })).toMatchObject({ batch: [setOp({ fill: { type: "image", src: "placeholder:card" } })] });
  });

  it("image to placeholder takes the seed from a placeholder source and from the node otherwise", () => {
    expect(plan(changeFillKind("placeholder"), { id: "card", fill: { type: "image", src: "placeholder:ramen", fit: "contain" } })).toMatchObject({
      batch: [setOp({ fill: { type: "placeholder", seed: "ramen" } })],
    });
    expect(plan(changeFillKind("placeholder"), { id: "card", fill: { type: "image", src: "images/hero.png" } })).toMatchObject({
      batch: [setOp({ fill: { type: "placeholder", seed: "card" } })],
    });
  });

  it("image and placeholder to colour, gradient or none", () => {
    const image = { type: "image", src: "images/hero.png", fit: "cover" };
    const placeholder = { type: "placeholder", seed: "ramen" };
    expect(plan(changeFillKind("solid"), { id: "card", fill: image })).toMatchObject({ batch: [setOp({ fill: "#D9D9D9" })] });
    expect(plan(changeFillKind("solid"), { id: "card", fill: placeholder })).toMatchObject({ batch: [setOp({ fill: "#D9D9D9" })] });
    expect(plan(changeFillKind("linear"), { id: "card", fill: image })).toMatchObject({
      batch: [setOp({ fill: { type: "linear", angle: 180, stops: [{ at: 0, color: "#D9D9D9" }, { at: 1, color: "#FFFFFF" }] } })],
    });
    expect(plan(changeFillKind("none"), { id: "card", fill: placeholder })).toMatchObject({ batch: [unsetOp(["fill"])] });
  });

  it("does nothing when the view already holds the kind", () => {
    expect(plan(changeFillKind("placeholder"), { id: "card", fill: { type: "placeholder", seed: "ramen" } })).toMatchObject({ batch: [] });
    expect(plan(changeFillKind("image"), { id: "card", fill: { type: "image", src: "images/a.png" } })).toMatchObject({ batch: [] });
  });

  it("refuses when a later evaluation finds a fill other than the one it first saw", () => {
    const choose = later(changeFillKind("placeholder"));
    expect(choose({ id: "card", fill: "#FF0000" })).toMatchObject({ batch: [setOp({ fill: { type: "placeholder", seed: "card" } })] });
    expect(choose({ id: "card", fill: "#FF0000" })).toMatchObject({ batch: [setOp({ fill: { type: "placeholder", seed: "card" } })] });
    expect(choose({ id: "card", fill: gradient })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
    const toImage = later(changeFillKind("image"));
    toImage({ id: "card", fill: { type: "placeholder", seed: "a" } });
    expect(toImage({ id: "card", fill: { type: "placeholder", seed: "b" } })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
    const toSolid = later(changeFillKind("solid"));
    toSolid({ id: "card", fill: gradient });
    expect(toSolid({ id: "card", fill: { type: "image", src: "a.png" } })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
  });
});

describe("one key of a placeholder or image paint", () => {
  const placeholder = { type: "placeholder", seed: "ramen" };
  const image = { type: "image", src: "images/hero.png", fit: "cover" };

  it("sets the one key of a paint of that type and refuses on any other fill", () => {
    expect(plan(setPaintKey("placeholder", "seed", "pasta"), { id: "card", fill: placeholder })).toMatchObject({
      batch: [setOp({ "fill.seed": "pasta" })],
      label: "change placeholder seed of card",
    });
    expect(plan(setPaintKey("placeholder", "label", "Dish"), { id: "card", fill: placeholder })).toMatchObject({
      batch: [setOp({ "fill.label": "Dish" })],
      label: "change placeholder label of card",
    });
    expect(plan(setPaintKey("placeholder", "style", "avatar"), { id: "card", fill: placeholder })).toMatchObject({
      batch: [setOp({ "fill.style": "avatar" })],
      label: "change placeholder style of card",
    });
    expect(plan(setPaintKey("image", "src", "images/b.png"), { id: "card", fill: image })).toMatchObject({
      batch: [setOp({ "fill.src": "images/b.png" })],
      label: "change image source of card",
    });
    expect(plan(setPaintKey("image", "fit", "contain"), { id: "card", fill: image })).toMatchObject({
      batch: [setOp({ "fill.fit": "contain" })],
      label: "change image fit of card",
    });
    expect(plan(setPaintKey("placeholder", "seed", "pasta"), { id: "card", fill: "#FF0000" })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
    expect(plan(setPaintKey("placeholder", "seed", "pasta"), { id: "card", fill: image })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
    expect(plan(setPaintKey("image", "fit", "fill"), { id: "card", fill: placeholder })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
    expect(plan(setPaintKey("image", "fit", "fill"), { id: "card" })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
    expect(plan(setPaintKey("image", "fit", "fill"), null)).toMatchObject({ refused: CHANGED_BY_ANOTHER });
  });

  it("unsets the one key, does nothing when it is already absent and refuses on any other fill", () => {
    expect(plan(unsetPaintKey("placeholder", "label"), { id: "card", fill: { ...placeholder, label: "Dish" } })).toMatchObject({
      batch: [unsetOp(["fill.label"])],
      label: "reset placeholder label of card",
    });
    expect(plan(unsetPaintKey("placeholder", "label"), { id: "card", fill: placeholder })).toMatchObject({ batch: [] });
    expect(plan(unsetPaintKey("placeholder", "style"), { id: "card", fill: { ...placeholder, style: "avatar" } })).toMatchObject({ batch: [unsetOp(["fill.style"])] });
    expect(plan(unsetPaintKey("image", "fit"), { id: "card", fill: { ...image, fit: "fill" } })).toMatchObject({
      batch: [unsetOp(["fill.fit"])],
      label: "reset image fit of card",
    });
    expect(plan(unsetPaintKey("placeholder", "label"), { id: "card", fill: image })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
  });
});

describe("the source of an image node or an image fill", () => {
  it("sets src on the node and fill.src only on an image fill", () => {
    expect(plan(setSource("src", "images/a.png"), { id: "card", type: "image", src: "images/b.png" })).toMatchObject({
      batch: [setOp({ src: "images/a.png" })],
      label: "change source of card",
    });
    expect(plan(setSource("src", "star"), null)).toMatchObject({ refused: CHANGED_BY_ANOTHER });
    expect(plan(setSource("fill.src", "images/a.png"), { id: "card", fill: { type: "image", src: "images/b.png" } })).toMatchObject({
      batch: [setOp({ "fill.src": "images/a.png" })],
      label: "change image source of card",
    });
    expect(plan(setSource("fill.src", "images/a.png"), { id: "card", fill: "#FF0000" })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
  });

  it("switches to a placeholder source with the seed from the name or id and refuses when the source moved", () => {
    expect(plan(switchSourceToPlaceholder("src"), { id: "card", type: "image", src: "images/a.png" })).toMatchObject({
      batch: [setOp({ src: "placeholder:card" })],
      label: "change source of card",
    });
    expect(plan(switchSourceToPlaceholder("src"), { id: "card", name: "Hero Shot", type: "image", src: "photo:food/ramen" })).toMatchObject({
      batch: [setOp({ src: "placeholder:hero-shot" })],
    });
    expect(plan(switchSourceToPlaceholder("fill.src"), { id: "card", fill: { type: "image", src: "images/a.png" } })).toMatchObject({
      batch: [setOp({ "fill.src": "placeholder:card" })],
      label: "change image source of card",
    });
    expect(plan(switchSourceToPlaceholder("fill.src"), { id: "card", fill: "#FF0000" })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
    const switching = later(switchSourceToPlaceholder("src"));
    switching({ id: "card", type: "image", src: "images/a.png" });
    expect(switching({ id: "card", type: "image", src: "images/a.png" })).toMatchObject({ batch: [setOp({ src: "placeholder:card" })] });
    expect(switching({ id: "card", type: "image", src: "images/other.png" })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
  });
});

describe("the seed of a placeholder source is written only while the view holds a placeholder source", () => {
  const imageFill = (src: unknown) => ({ id: "card", fill: { type: "image", src } });

  it("writes the one key on the node and on an image fill", () => {
    expect(plan(setPlaceholderSeed("src", "pasta"), { id: "card", type: "image", src: "placeholder:ramen" })).toMatchObject({
      batch: [setOp({ src: "placeholder:pasta" })],
      label: "change source of card",
    });
    expect(plan(setPlaceholderSeed("fill.src", "pasta"), imageFill("placeholder:ramen"))).toMatchObject({
      batch: [setOp({ "fill.src": "placeholder:pasta" })],
      label: "change image source of card",
    });
  });

  it("refuses and writes nothing when the view's source is an asset path, a bundled photo or absent", () => {
    for (const src of ["images/hero.png", "photo:food/ramen", undefined, ""]) {
      expect(plan(setPlaceholderSeed("src", "pasta"), { id: "card", type: "image", src })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
      expect(plan(setPlaceholderSeed("fill.src", "pasta"), imageFill(src))).toMatchObject({ refused: CHANGED_BY_ANOTHER });
    }
    expect(plan(setPlaceholderSeed("src", "pasta"), null)).toMatchObject({ refused: CHANGED_BY_ANOTHER });
  });

  it("refuses on a fill that is no longer an image fill", () => {
    expect(plan(setPlaceholderSeed("fill.src", "pasta"), { id: "card", fill: "#FF0000" })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
    expect(plan(setPlaceholderSeed("fill.src", "pasta"), { id: "card", fill: { type: "placeholder", seed: "ramen" } })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
    expect(plan(setPlaceholderSeed("fill.src", "pasta"), { id: "card" })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
  });

  it("lets the person's own quick edits both land, since each later evaluation still sees a placeholder", () => {
    const first = later(setPlaceholderSeed("src", "one"));
    const second = later(setPlaceholderSeed("src", "two"));
    expect(first({ id: "card", type: "image", src: "placeholder:ramen" })).toMatchObject({ batch: [setOp({ src: "placeholder:one" })] });
    expect(second({ id: "card", type: "image", src: "placeholder:one" })).toMatchObject({ batch: [setOp({ src: "placeholder:two" })] });
    expect(first({ id: "card", type: "image", src: "placeholder:ramen" })).toMatchObject({ batch: [setOp({ src: "placeholder:one" })] });
  });
});

describe("an asset path typed over a source", () => {
  it("is the whole value and wins over an asset path or a placeholder another writer set", () => {
    expect(plan(setAssetPath("src", "images/a.png", "placeholder:soup"), { id: "card", type: "image", src: "placeholder:ramen" })).toMatchObject({
      batch: [setOp({ src: "images/a.png" })],
    });
    expect(plan(setAssetPath("src", "images/a.png", "images/c.png"), { id: "card", type: "image", src: "images/b.png" })).toMatchObject({
      batch: [setOp({ src: "images/a.png" })],
    });
    expect(plan(setAssetPath("fill.src", "images/a.png", "images/c.png"), { id: "card", fill: { type: "image", src: "images/b.png" } })).toMatchObject({
      batch: [setOp({ "fill.src": "images/a.png" })],
    });
  });

  it("never replaces a bundled photo the person did not see", () => {
    expect(plan(setAssetPath("src", "images/a.png", "images/b.png"), { id: "card", type: "image", src: "photo:food/ramen" })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
    expect(plan(setAssetPath("src", "images/a.png", "photo:food/miso"), { id: "card", type: "image", src: "photo:food/ramen" })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
    expect(plan(setAssetPath("fill.src", "images/a.png", "images/b.png"), { id: "card", fill: { type: "image", src: "photo:food/ramen" } })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
  });

  it("replaces a bundled photo only when the person was looking at it and chose to switch away", () => {
    expect(plan(setAssetPath("src", "images/a.png", "photo:food/ramen"), { id: "card", type: "image", src: "photo:food/ramen" })).toMatchObject({
      batch: [setOp({ src: "images/a.png" })],
    });
  });

  it("refuses on a fill that is no longer an image fill", () => {
    expect(plan(setAssetPath("fill.src", "images/a.png", "images/b.png"), { id: "card", fill: "#FF0000" })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
  });
});

describe("the other keys of the image and the icon keep both writers' changes", () => {
  it("writes the fit as one key whatever the view's source is", () => {
    for (const src of ["placeholder:ramen", "images/hero.png", "photo:food/ramen"]) {
      expect(plan(setSource("src", "x"), { id: "card", type: "image", src })).toMatchObject({ batch: [setOp({ src: "x" })] });
    }
    expect(plan(setPaintKey("image", "fit", "fill"), { id: "card", fill: { type: "image", src: "images/other.png" } })).toMatchObject({
      batch: [setOp({ "fill.fit": "fill" })],
    });
  });
});
