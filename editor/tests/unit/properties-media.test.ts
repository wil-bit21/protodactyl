import { describe, expect, it, vi } from "vitest";
import { sectionsFor } from "../../src/panels/Properties";
import { send } from "../../src/ops";
import { FILL_KINDS } from "../../src/defaults";
import { batchAt, choose, click, commitText, control, exists, frameRaw, installHarness, labelAt, layoutNode, mount, root, sent, setOp, type, unsetOp, wait } from "./panel-harness";

vi.mock("../../src/ops", async () => (await import("./ops-mock")).opsMock());

const imageNode = (raw: Record<string, unknown>, view?: Record<string, unknown>) =>
  mount({ node: layoutNode("card", "image"), raw: { id: "card", type: "image", ...raw }, view: view ? { id: "card", type: "image", ...view } : undefined });
const iconNode = (raw: Record<string, unknown>) => mount({ node: layoutNode("card", "icon"), raw: { id: "card", type: "icon", ...raw } });
const unknownAsset = {
  ok: false,
  conflict: false,
  message: 'asset "images/nope.png" does not exist',
  code: "VALIDATION_FAILED",
  hint: 'asset paths are relative to design/assets/, e.g. "icons/check.svg"',
  details: { diagnostics: [{ at: "card.src", message: 'asset "images/nope.png" does not exist', hint: 'asset paths are relative to design/assets/, e.g. "icons/check.svg"' }] },
} as const;

describe("which sections a node shows", () => {
  it("shows Image for an image node and Icon for an icon node, placed after Position", () => {
    expect(sectionsFor("image", false)).toEqual(["identity", "size", "position", "image", "fill", "stroke", "radius", "effects", "visibility", "motion", "interaction", "compare"]);
    expect(sectionsFor("icon", false)).toEqual(["identity", "size", "position", "icon", "fill", "effects", "visibility", "motion", "interaction", "compare"]);
    expect(sectionsFor("frame", false)).not.toContain("image");
    expect(sectionsFor("frame", false)).not.toContain("icon");
    expect(sectionsFor("text", false)).not.toContain("icon");
  });
});

describe("the fill kinds", () => {
  installHarness();

  it("offer a placeholder before an image, beside colour and the gradients", () => {
    expect(FILL_KINDS.map(([value]) => value)).toEqual(["none", "solid", "linear", "radial", "placeholder", "image"]);
    mount({ raw: { ...frameRaw, fill: "#222222" } });
    const options = [...control<HTMLSelectElement>("select-fill.kind").options].map((option) => option.value);
    expect(options).toEqual(["none", "solid", "linear", "radial", "placeholder", "image"]);
  });

  it("colour to placeholder writes a valid placeholder paint with the seed from the node, in one send", async () => {
    mount({ raw: { ...frameRaw, fill: "#222222" } });
    await choose("select-fill.kind", "placeholder");
    expect(sent()).toHaveLength(1);
    expect(batchAt(0)).toEqual([setOp("card", { fill: { type: "placeholder", seed: "card" } })]);
    expect(labelAt(0)).toBe("change fill of card");
  });

  it("takes the seed from the node's name and from the sender's view, not the panel's copy", async () => {
    mount({ raw: { ...frameRaw, fill: "#222222" }, view: { ...frameRaw, name: "Burger Card", fill: "#222222" } });
    await choose("select-fill.kind", "placeholder");
    expect(batchAt(0)).toEqual([setOp("card", { fill: { type: "placeholder", seed: "burger-card" } })]);
  });

  it("placeholder to image keeps the seed in the source, and the view decides which seed", async () => {
    mount({
      raw: { ...frameRaw, fill: { type: "placeholder", seed: "ramen" } },
      view: { ...frameRaw, fill: { type: "placeholder", seed: "pasta" } },
    });
    await choose("select-fill.kind", "image");
    expect(batchAt(0)).toEqual([setOp("card", { fill: { type: "image", src: "placeholder:pasta" } })]);
  });

  it("image to colour and image to placeholder", async () => {
    mount({ raw: { ...frameRaw, fill: { type: "image", src: "images/hero.png" } } });
    await choose("select-fill.kind", "solid");
    expect(batchAt(0)).toEqual([setOp("card", { fill: "#D9D9D9" })]);
    await choose("select-fill.kind", "placeholder");
    expect(batchAt(1)).toEqual([setOp("card", { fill: { type: "placeholder", seed: "card" } })]);
  });

  it("a refusal from the plan shows under the kind select and writes nothing", async () => {
    mount({ raw: { ...frameRaw, fill: "#222222" }, view: { ...frameRaw, fill: "#222222" } });
    const { sendPlan } = await import("../../src/ops");
    vi.mocked(sendPlan).mockResolvedValueOnce({ ok: false, conflict: true, currentRev: null, message: "Changed by another writer. Your edit was not applied." });
    await choose("select-fill.kind", "image");
    expect(sent()).toHaveLength(0);
    expect(control<HTMLElement>("error-fill.kind").textContent).toContain("Changed by another writer");
  });
});

describe("the placeholder fill form", () => {
  installHarness();
  const placeholder = { ...frameRaw, fill: { type: "placeholder", seed: "ramen" } };

  it("shows seed, label and style with labels and no read-only line", () => {
    mount({ raw: placeholder });
    expect(control<HTMLInputElement>("input-fill.seed").value).toBe("ramen");
    expect(control<HTMLInputElement>("input-fill.label").value).toBe("");
    expect(control<HTMLSelectElement>("select-fill.style").value).toBe("photo");
    expect(root().querySelector('label[for="' + control("input-fill.seed").id + '"]')?.textContent).toBe("Seed");
    expect(exists("inspector-fill")).toBe(false);
    expect([...control<HTMLSelectElement>("select-fill.style").options].map((option) => option.value)).toEqual(["photo", "avatar"]);
  });

  it("sets the seed as one key and catches an empty or too long seed in the form", async () => {
    mount({ raw: placeholder });
    await commitText("input-fill.seed", "pasta");
    expect(batchAt(0)).toEqual([setOp("card", { "fill.seed": "pasta" })]);
    expect(labelAt(0)).toBe("change placeholder seed of card");
    await commitText("input-fill.seed", "");
    expect(sent()).toHaveLength(1);
    expect(control<HTMLElement>("error-fill.seed").textContent).toContain("Enter a seed");
    expect(control("input-fill.seed").getAttribute("aria-invalid")).toBe("true");
    await commitText("input-fill.seed", "x".repeat(65));
    expect(sent()).toHaveLength(1);
    expect(control<HTMLElement>("error-fill.seed").textContent).toContain("64");
  });

  it("sets the label and treats an empty label as unset", async () => {
    mount({ raw: { ...frameRaw, fill: { type: "placeholder", seed: "ramen", label: "Dish" } } });
    await commitText("input-fill.label", "Main dish");
    expect(batchAt(0)).toEqual([setOp("card", { "fill.label": "Main dish" })]);
    await commitText("input-fill.label", "");
    expect(batchAt(1)).toEqual([unsetOp("card", ["fill.label"])]);
    expect(labelAt(1)).toBe("reset placeholder label of card");
  });

  it("sets and resets the style", async () => {
    mount({ raw: { ...frameRaw, fill: { type: "placeholder", seed: "ramen", style: "avatar" } } });
    await choose("select-fill.style", "photo");
    expect(batchAt(0)).toEqual([setOp("card", { "fill.style": "photo" })]);
    await click("reset-fill.style");
    expect(batchAt(1)).toEqual([unsetOp("card", ["fill.style"])]);
  });

  it("writes against the view: another writer made the fill an image, so nothing is written and the message shows", async () => {
    mount({ raw: placeholder, view: { ...frameRaw, fill: { type: "image", src: "images/hero.png" } } });
    await commitText("input-fill.seed", "pasta");
    expect(sent()).toHaveLength(0);
    expect(control<HTMLElement>("error-fill.seed").textContent).toContain("Changed by another writer");
  });
});

describe("the image fill form", () => {
  installHarness();
  const image = { ...frameRaw, fill: { type: "image", src: "images/hero.png", fit: "contain" } };

  it("shows the asset path and the fit, not a read-only line", () => {
    mount({ raw: image });
    expect(control<HTMLSelectElement>("select-fill.src.kind").value).toBe("asset");
    expect(control<HTMLInputElement>("input-fill.src").value).toBe("images/hero.png");
    expect(control<HTMLSelectElement>("select-fill.fit").value).toBe("contain");
    expect(exists("inspector-fill")).toBe(false);
    expect([...control<HTMLSelectElement>("select-fill.fit").options].map((option) => option.value)).toEqual(["cover", "contain", "fill"]);
  });

  it("sets the source and the fit as single keys and resets the fit", async () => {
    mount({ raw: image });
    await commitText("input-fill.src", "images/other.png");
    expect(batchAt(0)).toEqual([setOp("card", { "fill.src": "images/other.png" })]);
    expect(labelAt(0)).toBe("change image source of card");
    await choose("select-fill.fit", "fill");
    expect(batchAt(1)).toEqual([setOp("card", { "fill.fit": "fill" })]);
    expect(labelAt(1)).toBe("change image fit of card");
    await click("reset-fill.fit");
    expect(batchAt(2)).toEqual([unsetOp("card", ["fill.fit"])]);
    expect(labelAt(2)).toBe("reset image fit of card");
  });

  it("writes against the view: another writer made the fill a placeholder, so the source and the fit are refused and nothing is written", async () => {
    mount({ raw: image, view: { ...frameRaw, fill: { type: "placeholder", seed: "ramen" } } });
    await commitText("input-fill.src", "images/other.png");
    expect(sent()).toHaveLength(0);
    expect(control<HTMLElement>("error-fill.src").textContent).toContain("Changed by another writer");
    await choose("select-fill.fit", "fill");
    expect(sent()).toHaveLength(0);
    expect(control<HTMLElement>("error-fill.fit").textContent).toContain("Changed by another writer");
  });

  it("an empty path is caught in the form", async () => {
    mount({ raw: image });
    await commitText("input-fill.src", "  ");
    expect(sent()).toHaveLength(0);
    expect(control<HTMLElement>("error-fill.src").textContent).toContain("asset path");
  });

  it("shows the unknown asset message and its hint under the source and keeps the typed text", async () => {
    vi.mocked(send).mockResolvedValueOnce(unknownAsset);
    mount({ raw: image });
    await commitText("input-fill.src", "images/nope.png");
    await wait(20);
    const alert = control<HTMLElement>("error-fill.src");
    expect(alert.getAttribute("role")).toBe("alert");
    expect(alert.textContent).toContain('asset "images/nope.png" does not exist');
    expect(alert.textContent).toContain("relative to design/assets/");
    expect(control<HTMLInputElement>("input-fill.src").value).toBe("images/nope.png");
    expect(control("input-fill.src").getAttribute("aria-invalid")).toBe("true");
    await type("input-fill.src", "images/nope2.png");
    expect(exists("error-fill.src")).toBe(false);
  });

  it("switches the source of an image fill to the placeholder form in one send", async () => {
    mount({ raw: image });
    await choose("select-fill.src.kind", "placeholder");
    expect(batchAt(0)).toEqual([setOp("card", { "fill.src": "placeholder:card" })]);
    expect(labelAt(0)).toBe("change image source of card");
  });

  it("shows a bundled photo source as it is, keeps fit editable and never asks the server about it", async () => {
    mount({ raw: { ...frameRaw, fill: { type: "image", src: "photo:food/ramen" } } });
    expect(exists("input-fill.src")).toBe(false);
    const line = control<HTMLElement>("source-photo-fill.src");
    expect(line.textContent).toContain("bundled photo");
    expect(line.textContent).toContain("photo:food/ramen");
    expect(control<HTMLSelectElement>("select-fill.src.kind").value).toBe("photo");
    await choose("select-fill.fit", "contain");
    expect(batchAt(0)).toEqual([setOp("card", { "fill.fit": "contain" })]);
  });
});

describe("the image node", () => {
  installHarness();

  it("shows a placeholder source as a seed field and the fit", () => {
    imageNode({ src: "placeholder:ramen" });
    expect(control<HTMLSelectElement>("select-src.kind").value).toBe("placeholder");
    expect(control<HTMLInputElement>("input-src.seed").value).toBe("ramen");
    expect(exists("input-src")).toBe(false);
    expect(control<HTMLSelectElement>("select-fit").value).toBe("cover");
    expect([...control<HTMLSelectElement>("select-src.kind").options].map((option) => option.value)).toEqual(["placeholder", "asset"]);
  });

  it("sets the seed through the source and catches an empty seed", async () => {
    imageNode({ src: "placeholder:ramen" });
    await commitText("input-src.seed", "pasta");
    expect(batchAt(0)).toEqual([setOp("card", { src: "placeholder:pasta" })]);
    expect(labelAt(0)).toBe("change source of card");
    await commitText("input-src.seed", "");
    expect(sent()).toHaveLength(1);
    expect(control<HTMLElement>("error-src.seed").textContent).toContain("Enter a seed");
  });

  it("shows an asset path and sets it as one key", async () => {
    imageNode({ src: "images/hero.png", fit: "fill" });
    expect(control<HTMLSelectElement>("select-src.kind").value).toBe("asset");
    expect(control<HTMLInputElement>("input-src").value).toBe("images/hero.png");
    expect(control<HTMLSelectElement>("select-fit").value).toBe("fill");
    await commitText("input-src", "images/other.png");
    expect(batchAt(0)).toEqual([setOp("card", { src: "images/other.png" })]);
  });

  it("sets and resets the fit as the node's own key", async () => {
    imageNode({ src: "images/hero.png", fit: "fill" });
    await choose("select-fit", "contain");
    expect(batchAt(0)).toEqual([setOp("card", { fit: "contain" })]);
    expect(labelAt(0)).toBe("change image fit of card");
    await click("reset-fit");
    expect(batchAt(1)).toEqual([unsetOp("card", ["fit"])]);
    expect(labelAt(1)).toBe("reset image fit of card");
  });

  it("switches from an asset to a placeholder in one send with the seed from the view", async () => {
    imageNode({ src: "images/hero.png" }, { name: "Hero Shot", src: "images/hero.png" });
    await choose("select-src.kind", "placeholder");
    expect(sent()).toHaveLength(1);
    expect(batchAt(0)).toEqual([setOp("card", { src: "placeholder:hero-shot" })]);
    expect(labelAt(0)).toBe("change source of card");
  });

  it("switches from a placeholder to an asset path without writing, and writes when a path is entered", async () => {
    imageNode({ src: "placeholder:ramen" });
    await choose("select-src.kind", "asset");
    expect(sent()).toHaveLength(0);
    expect(control<HTMLSelectElement>("select-src.kind").value).toBe("asset");
    expect(control<HTMLInputElement>("input-src").value).toBe("");
    await commitText("input-src", "images/hero.png");
    expect(batchAt(0)).toEqual([setOp("card", { src: "images/hero.png" })]);
  });

  it("keeps the asset path mode through an optimistic change and its rollback, and drops it when another writer sets a placeholder", async () => {
    imageNode({ src: "placeholder:ramen" });
    await choose("select-src.kind", "asset");
    imageNode({ src: "images/typed.png" });
    await wait();
    expect(control<HTMLSelectElement>("select-src.kind").value).toBe("asset");
    expect(control<HTMLInputElement>("input-src").value).toBe("images/typed.png");
    imageNode({ src: "placeholder:ramen" });
    await wait();
    expect(control<HTMLSelectElement>("select-src.kind").value).toBe("asset");
    expect(control<HTMLInputElement>("input-src").value).toBe("");
    imageNode({ src: "placeholder:soup" });
    await wait();
    expect(exists("input-src")).toBe(false);
    expect(control<HTMLInputElement>("input-src.seed").value).toBe("soup");
  });

  it("refuses the switch to a placeholder when the view's source moved", async () => {
    imageNode({ src: "images/hero.png" }, { src: "images/hero.png" });
    const { sendPlan } = await import("../../src/ops");
    vi.mocked(sendPlan).mockResolvedValueOnce({ ok: false, conflict: true, currentRev: null, message: "Changed by another writer. Your edit was not applied." });
    await choose("select-src.kind", "placeholder");
    expect(sent()).toHaveLength(0);
    expect(control<HTMLElement>("error-src.kind").textContent).toContain("Changed by another writer");
  });

  it("shows the unknown asset message under the source and keeps the typed text", async () => {
    vi.mocked(send).mockResolvedValueOnce(unknownAsset);
    imageNode({ src: "images/hero.png" });
    await commitText("input-src", "images/nope.png");
    await wait(20);
    const alert = control<HTMLElement>("error-src");
    expect(alert.textContent).toContain("does not exist");
    expect(alert.textContent).toContain("relative to design/assets/");
    expect(control<HTMLInputElement>("input-src").value).toBe("images/nope.png");
  });

  it("shows a bundled photo as a read-only line with the fit still editable, and lets the kind change away", async () => {
    imageNode({ src: "photo:food/ramen" });
    expect(sent()).toHaveLength(0);
    const line = control<HTMLElement>("source-photo-src");
    expect(line.textContent).toContain("bundled photo");
    expect(line.textContent).toContain("photo:food/ramen");
    expect(line.getAttribute("title")).toBe("photo:food/ramen");
    expect(exists("input-src")).toBe(false);
    expect(exists("error-src")).toBe(false);
    expect([...control<HTMLSelectElement>("select-src.kind").options].map((option) => option.value)).toEqual(["placeholder", "photo", "asset"]);
    expect(control<HTMLSelectElement>("select-src.kind").value).toBe("photo");
    await choose("select-fit", "contain");
    expect(batchAt(0)).toEqual([setOp("card", { fit: "contain" })]);
    await choose("select-src.kind", "placeholder");
    expect(batchAt(1)).toEqual([setOp("card", { src: "placeholder:card" })]);
    expect(JSON.stringify(sent())).not.toContain("photo:food/ramen");
  });

  it("offers a source of photo:id the same way", () => {
    imageNode({ src: "photo:p-1234" });
    expect(control<HTMLElement>("source-photo-src").textContent).toContain("photo:p-1234");
  });

  it("shows fit only on an image node", () => {
    mount();
    expect(exists("select-fit")).toBe(false);
    expect(exists("props-image")).toBe(false);
  });
});

describe("the icon node", () => {
  installHarness();

  it("shows the icon name in a text field with a button that opens the picker", () => {
    iconNode({ src: "search" });
    expect(control<HTMLInputElement>("input-src").value).toBe("search");
    const button = control<HTMLButtonElement>("icon-button-src");
    expect(button.getAttribute("aria-haspopup")).toBe("dialog");
    expect(button.getAttribute("aria-label")).toBe("Choose an icon");
    expect(exists("props-icon")).toBe(true);
  });

  it("writes a typed icon name as one key and an empty name as unset", async () => {
    iconNode({ src: "search" });
    await commitText("input-src", "bell");
    expect(batchAt(0)).toEqual([setOp("card", { src: "bell" })]);
    await commitText("input-src", "");
    expect(batchAt(1)).toEqual([unsetOp("card", ["src"])]);
  });

  it("shows the server's unknown icon message and hint under the field and keeps the typed name", async () => {
    vi.mocked(send).mockResolvedValueOnce({
      ok: false,
      conflict: false,
      message: 'icon "serch" does not exist',
      code: "VALIDATION_FAILED",
      hint: 'did you mean "search"?',
      details: { diagnostics: [{ at: "card.src", message: 'icon "serch" does not exist', hint: 'did you mean "search"?' }] },
    });
    iconNode({ src: "search" });
    await commitText("input-src", "serch");
    await wait(20);
    const alert = control<HTMLElement>("error-src");
    expect(alert.textContent).toContain('icon "serch" does not exist');
    expect(alert.textContent).toContain("did you mean");
    expect(control<HTMLInputElement>("input-src").value).toBe("serch");
  });
});

describe("a stored refusal", () => {
  installHarness();
  const refusal = { ok: false, conflict: true, currentRev: null, message: "Changed by another writer. Your edit was not applied." } as const;
  const shadow = { type: "drop-shadow", x: 0, y: 2, blur: 8, spread: 0, color: "#00000040" };
  const blur = { type: "layer-blur", radius: 4 };

  it("is dropped when another effect appears at the same index later", async () => {
    const { sendPlan } = await import("../../src/ops");
    vi.mocked(sendPlan).mockResolvedValueOnce(refusal);
    mount({ raw: { ...frameRaw, effects: [shadow] } });
    await click("remove-effect-0");
    expect(exists("error-effects.0")).toBe(true);
    mount({ raw: { ...frameRaw, effects: [blur] } });
    await wait();
    expect(exists("remove-effect-0")).toBe(true);
    expect(exists("error-effects.0")).toBe(false);
    expect(exists("section-error-effects")).toBe(false);
  });

  it("is dropped when the effect was removed and another writer added a new one at its index", async () => {
    const { sendPlan } = await import("../../src/ops");
    vi.mocked(sendPlan).mockResolvedValueOnce(refusal);
    mount({ raw: { ...frameRaw, effects: [shadow] } });
    await click("remove-effect-0");
    mount({ raw: { ...frameRaw } });
    await wait();
    expect(exists("section-error-effects")).toBe(true);
    mount({ raw: { ...frameRaw, effects: [blur] } });
    await wait();
    expect(exists("error-effects.0")).toBe(false);
    expect(exists("section-error-effects")).toBe(false);
  });

  it("stays while the effect it was raised for is unchanged", async () => {
    const { sendPlan } = await import("../../src/ops");
    vi.mocked(sendPlan).mockResolvedValueOnce(refusal);
    mount({ raw: { ...frameRaw, effects: [shadow] } });
    await click("remove-effect-0");
    mount({ raw: { ...frameRaw, effects: [shadow] } });
    await wait();
    expect(exists("error-effects.0")).toBe(true);
  });
});

describe("a seed edit against the view", () => {
  installHarness();
  const fillImage = (src: string, extra: Record<string, unknown> = {}) => ({ ...frameRaw, fill: { type: "image", src, ...extra } });

  it("is refused on an image node whose source another writer made an asset path, and the agent's source is not written over", async () => {
    imageNode({ src: "placeholder:ramen" }, { src: "images/hero.png" });
    await commitText("input-src.seed", "pasta");
    expect(sent()).toHaveLength(0);
    expect(control<HTMLElement>("props-image").textContent).toContain("Changed by another writer");
  });

  it("is refused on an image node whose source another writer made a bundled photo", async () => {
    imageNode({ src: "placeholder:ramen" }, { src: "photo:food/ramen" });
    await commitText("input-src.seed", "pasta");
    expect(sent()).toHaveLength(0);
    expect(control<HTMLElement>("props-image").textContent).toContain("Changed by another writer");
  });

  it("is refused on an image fill whose source another writer made an asset path or a bundled photo", async () => {
    for (const src of ["images/hero.png", "photo:food/ramen"]) {
      mount({ raw: fillImage("placeholder:ramen"), view: fillImage(src) });
      await commitText("input-fill.src.seed", "pasta");
      expect(sent()).toHaveLength(0);
      expect(control<HTMLElement>("props-fill").textContent).toContain("Changed by another writer");
    }
  });

  it("is refused on an image fill that another writer made a colour", async () => {
    mount({ raw: fillImage("placeholder:ramen"), view: { ...frameRaw, fill: "#123456" } });
    await commitText("input-fill.src.seed", "pasta");
    expect(sent()).toHaveLength(0);
  });

  it("still writes when the view's source is a placeholder with another seed, and twice in a row", async () => {
    imageNode({ src: "placeholder:ramen" }, { src: "placeholder:soup" });
    await commitText("input-src.seed", "pasta");
    await commitText("input-src.seed", "sushi");
    expect(sent()).toHaveLength(2);
    expect(batchAt(0)).toEqual([setOp("card", { src: "placeholder:pasta" })]);
    expect(batchAt(1)).toEqual([setOp("card", { src: "placeholder:sushi" })]);
  });

  it("does not let an asset path replace a bundled photo the panel did not show", async () => {
    imageNode({ src: "images/a.png" }, { src: "photo:food/ramen" });
    await commitText("input-src", "images/b.png");
    expect(sent()).toHaveLength(0);
    expect(control<HTMLElement>("props-image").textContent).toContain("Changed by another writer");
  });
});

describe("the other image keys against an agent's change", () => {
  installHarness();

  it("writes the fit alone when the agent changed the node's source", async () => {
    imageNode({ src: "placeholder:ramen" }, { src: "images/hero.png", fit: "contain" });
    await choose("select-fit", "fill");
    expect(batchAt(0)).toEqual([setOp("card", { fit: "fill" })]);
  });

  it("writes the source alone when the agent changed the node's fit", async () => {
    imageNode({ src: "images/a.png", fit: "cover" }, { src: "images/a.png", fit: "fill" });
    await commitText("input-src", "images/b.png");
    expect(batchAt(0)).toEqual([setOp("card", { src: "images/b.png" })]);
  });

  it("writes the fill's fit alone when the agent changed the fill's source, and the source alone when the agent changed the fit", async () => {
    const fill = (extra: Record<string, unknown>) => ({ ...frameRaw, fill: { type: "image", ...extra } });
    mount({ raw: fill({ src: "images/a.png", fit: "cover" }), view: fill({ src: "images/z.png", fit: "cover" }) });
    await choose("select-fill.fit", "fill");
    expect(batchAt(0)).toEqual([setOp("card", { "fill.fit": "fill" })]);
    mount({ raw: fill({ src: "images/a.png", fit: "cover" }), view: fill({ src: "images/a.png", fit: "contain" }) });
    await commitText("input-fill.src", "images/b.png");
    expect(batchAt(1)).toEqual([setOp("card", { "fill.src": "images/b.png" })]);
  });
});
