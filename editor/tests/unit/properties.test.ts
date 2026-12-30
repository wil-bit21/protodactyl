import { readFileSync } from "node:fs";
import { join } from "node:path";
import { h, render } from "preact";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fieldNoun, planEdit, removeField, resetField, setField, unsetField, type EditTarget } from "../../src/edit-target";
import type { LayoutNode } from "../../src/panels/geometry";
import { Properties, type ComponentDoc, type PropertiesProps } from "../../src/panels/Properties";
import { project, resetStore } from "../../src/store";
import { cancelPreview, preview, send } from "../../src/ops";
import { planView } from "./ops-mock";
import { ACCEPTED_TOKEN_TYPES, pickerTokens, resolveTokenValue, tokenEntries } from "../../src/panels/TokenPicker";

vi.mock("../../src/ops", async () => (await import("./ops-mock")).opsMock());

const target: EditTarget = { screen: "login", node: "title", state: null };

const tokens = {
  $modes: ["light", "dark"],
  color: {
    $type: "color",
    primary: { $value: { light: "#2563EB", dark: "#60A5FA" } },
    surface: { $value: "#FFFFFF" },
    brand: { $value: "{color.primary}" },
  },
  space: {
    md: { $type: "dimension", $value: 16 },
    sm: { $type: "dimension", $value: 8 },
  },
  type: {
    headline: {
      $type: "typography",
      $value: { fontFamily: "Inter", fontSize: 24, fontWeight: 700, lineHeight: 32 },
    },
  },
  elevation: {
    md: {
      $type: "shadow",
      $value: { color: "#00000033", offsetX: 0, offsetY: 4, blur: 8, spread: 0 },
    },
  },
  opacity: { half: { $type: "number", $value: 0.5 } },
  weight: { bold: { $type: "fontWeight", $value: 700 } },
  motion: { fast: { $type: "duration", $value: 200 } },
};

describe("edit-target", () => {
  it("writes a number as one node.set with a plain label", () => {
    expect(setField(target, "layout.gap", 12)).toEqual({
      batch: [{ op: "node.set", screen: "login", id: "title", set: { "layout.gap": 12 } }],
      label: "change gap of title",
    });
  });

  it("writes a token reference as the string the file holds", () => {
    expect(setField(target, "fill", "{color.primary}")).toEqual({
      batch: [{ op: "node.set", screen: "login", id: "title", set: { fill: "{color.primary}" } }],
      label: "change fill of title",
    });
  });

  it("writes a reset as node.unset", () => {
    expect(unsetField(target, "layout.gap")).toEqual({
      batch: [{ op: "node.unset", screen: "login", id: "title", keys: ["layout.gap"] }],
      label: "reset gap of title",
    });
  });

  it("names one side of the padding and one corner of the radius by their field", () => {
    expect(setField(target, "layout.padding.1", 20)).toEqual({
      batch: [{ op: "node.set", screen: "login", id: "title", set: { "layout.padding.1": 20 } }],
      label: "change padding of title",
    });
    expect(setField(target, "radius.2", "{radius.md}")).toEqual({
      batch: [{ op: "node.set", screen: "login", id: "title", set: { "radius.2": "{radius.md}" } }],
      label: "change radius of title",
    });
  });

  it("writes an effect list entry by its index", () => {
    expect(setField(target, "effects.0.blur", 12)).toEqual({
      batch: [{ op: "node.set", screen: "login", id: "title", set: { "effects.0.blur": 12 } }],
      label: "change effects of title",
    });
    const list = [{ type: "drop-shadow", x: 0, y: 2, blur: 6, spread: 0, color: "#00000033" }];
    expect(setField(target, "effects", list).batch[0]).toEqual({ op: "node.set", screen: "login", id: "title", set: { effects: list } });
  });

  it("writes an instance prop and a variant by name", () => {
    const instance: EditTarget = { screen: "login", node: "submit", state: null };
    expect(setField(instance, "props.label", "Go")).toEqual({
      batch: [{ op: "node.set", screen: "login", id: "submit", set: { "props.label": "Go" } }],
      label: "change label prop of submit",
    });
    expect(setField(instance, "variant.kind", "secondary").label).toBe("change kind variant of submit");
    expect(unsetField(instance, "props.label").label).toBe("reset label prop of submit");
  });

  it("puts several fields of one change into one node.set and the unsets after it", () => {
    const plan = planEdit(target, [
      { kind: "set", field: "layout.padding", value: [8, 8, 8, 8] },
      { kind: "set", field: "layout.gap", value: 4 },
      { kind: "unset", field: "radius" },
    ]);
    expect(plan.batch).toEqual([
      { op: "node.set", screen: "login", id: "title", set: { "layout.padding": [8, 8, 8, 8], "layout.gap": 4 } },
      { op: "node.unset", screen: "login", id: "title", keys: ["radius"] },
    ]);
    expect(plan.label).toBe("change padding of title");
  });

  it("sends nothing for an empty change and never starts a label with undo or redo", () => {
    expect(planEdit(target, []).batch).toEqual([]);
    for (const field of ["fill", "text", "visible", "opacity", "size.w", "constraints.h", "stroke.width", "style", "align"]) {
      const label = setField(target, field, 1).label;
      expect(label).not.toMatch(/^(undo|redo) /);
      expect(label.length).toBeLessThanOrEqual(80);
    }
    expect(fieldNoun("size.minW")).toBe("min width");
  });
});

describe("edit-target resets and removals", () => {
  const set = (field: string, value: unknown) => ({ batch: [{ op: "node.set", screen: "login", id: "title", set: { [field]: value } }] });

  it("resets a required nested field by writing its default and never by unsetting the object", () => {
    expect(resetField(target, "position.x")).toEqual({ ...set("position.x", 0), label: "reset x of title" });
    expect(resetField(target, "position.y")).toEqual({ ...set("position.y", 0), label: "reset y of title" });
    expect(resetField(target, "constraints.h")).toEqual({ ...set("constraints.h", "left"), label: "reset horizontal constraint of title" });
    expect(resetField(target, "constraints.v")).toEqual({ ...set("constraints.v", "top"), label: "reset vertical constraint of title" });
    expect(resetField(target, "fill.angle")).toEqual({ ...set("fill.angle", 180), label: "reset angle of title" });
    expect(resetField(target, "stroke.width")).toEqual({ ...set("stroke.width", 1), label: "reset stroke width of title" });
    expect(resetField(target, "stroke.color")).toEqual({ ...set("stroke.color", "#000000"), label: "reset stroke color of title" });
    expect(resetField(target, "effects.1.blur")).toEqual({ ...set("effects.1.blur", 8), label: "reset effects of title" });
    expect(resetField(target, "effects.1.color")).toEqual({ ...set("effects.1.color", "#00000033"), label: "reset effects of title" });
  });

  it("resets an optional nested field with node.unset of exactly that key", () => {
    for (const [field, label] of [
      ["stroke.align", "reset stroke alignment of title"],
      ["stroke.dash", "reset stroke dash of title"],
      ["style.fontSize", "reset text style of title"],
      ["layout.gap", "reset gap of title"],
    ] as const) {
      expect(resetField(target, field)).toEqual({
        batch: [{ op: "node.unset", screen: "login", id: "title", keys: [field] }],
        label,
      });
    }
  });

  it("resets one side of the padding or one corner of the radius to zero", () => {
    expect(resetField(target, "layout.padding.2")).toEqual({ ...set("layout.padding.2", 0), label: "reset padding of title" });
    expect(resetField(target, "radius.3")).toEqual({ ...set("radius.3", 0), label: "reset radius of title" });
  });

  it("takes the value from the caller when the default depends on the node", () => {
    expect(resetField(target, "effects.1.radius", 12)).toEqual({ ...set("effects.1.radius", 12), label: "reset effects of title" });
  });

  it("removes a whole group as one op and says so in the label", () => {
    for (const [field, label] of [
      ["position", "remove position of title"],
      ["constraints", "remove constraints of title"],
      ["layout", "remove layout of title"],
      ["stroke", "remove stroke of title"],
      ["layout.padding", "remove padding of title"],
    ] as const) {
      expect(removeField(target, field)).toEqual({
        batch: [{ op: "node.unset", screen: "login", id: "title", keys: [field] }],
        label,
      });
    }
  });

  it("builds the whole batch of a nested change with a reset and a removal in it", () => {
    const plan = planEdit(target, [
      { kind: "set", field: "fill.stops.1.color", value: "#FF0000" },
      { kind: "set", field: "fill.angle", value: 180, verb: "reset" },
      { kind: "unset", field: "stroke.dash" },
    ]);
    expect(plan.batch).toEqual([
      { op: "node.set", screen: "login", id: "title", set: { "fill.stops.1.color": "#FF0000", "fill.angle": 180 } },
      { op: "node.unset", screen: "login", id: "title", keys: ["stroke.dash"] },
    ]);
    expect(plan.label).toBe("change fill of title");
  });

  it("writes nothing for a node in a state view until states can be edited", () => {
    const view: EditTarget = { screen: "login", node: "title", state: "error" };
    expect(setField(view, "layout.gap", 4).batch).toEqual([]);
    expect(resetField(view, "position.x").batch).toEqual([]);
    expect(removeField(view, "layout").batch).toEqual([]);
  });
});

describe("token picker model", () => {
  it("picker_filters_by_type", () => {
    const entries = tokenEntries(tokens, "light");
    expect(pickerTokens(entries, "color", "").map((entry) => entry.path)).toEqual(["color.brand", "color.primary", "color.surface"]);
    expect(pickerTokens(entries, "dimension", "").map((entry) => entry.path)).toEqual([
      "motion.fast",
      "opacity.half",
      "space.md",
      "space.sm",
      "weight.bold",
    ]);
    expect(pickerTokens(entries, "typography", "").map((entry) => entry.path)).toEqual(["type.headline"]);
    expect(pickerTokens(entries, "shadow", "").map((entry) => entry.path)).toEqual(["elevation.md"]);
  });

  it("filters the list by what is typed, in the path or in the value", () => {
    const entries = tokenEntries(tokens, "light");
    expect(pickerTokens(entries, "color", "pri").map((entry) => entry.path)).toEqual(["color.primary"]);
    expect(pickerTokens(entries, "color", "ffffff").map((entry) => entry.path)).toEqual(["color.surface"]);
    expect(pickerTokens(entries, "dimension", "zzz")).toEqual([]);
  });

  it("shows the values of the current mode and follows an alias", () => {
    const light = tokenEntries(tokens, "light");
    const dark = tokenEntries(tokens, "dark");
    const value = (list: typeof light, path: string) => list.find((entry) => entry.path === path)?.value;
    expect(value(light, "color.primary")).toBe("#2563EB");
    expect(value(dark, "color.primary")).toBe("#60A5FA");
    expect(value(dark, "color.brand")).toBe("#60A5FA");
    expect(value(dark, "color.surface")).toBe("#FFFFFF");
    expect(value(dark, "type.headline")).toEqual({ fontFamily: "Inter", fontSize: 24, fontWeight: 700, lineHeight: 32 });
    expect(resolveTokenValue(tokens, "color.brand", "dark")).toBe("#60A5FA");
    expect(resolveTokenValue(tokens, "color.missing", "dark")).toBeUndefined();
  });
});

function layoutNode(id: string, type: string, extra: Partial<LayoutNode> = {}): LayoutNode {
  return {
    id,
    type,
    box: [0, 0, 200, 100],
    size: { w: 200, h: 100 },
    resolved: {},
    tokens: {},
    children: [],
    ...extra,
  };
}

const frameRaw = {
  id: "card",
  type: "frame",
  layout: { mode: "column", gap: 8, padding: [24, 24, 24, 24], align: "stretch" },
  size: { w: "fill", h: 120 },
  fill: "{color.surface}",
  radius: 12,
};

const buttonDoc: ComponentDoc = {
  props: { label: { type: "text", default: "Button" }, icon: { type: "icon", default: null }, busy: { type: "boolean", default: false } },
  variants: { kind: ["primary", "secondary", "ghost"], disabled: [false, true] },
};

let host: HTMLElement;

function mount(overrides: Partial<PropertiesProps> & { key?: string } = {}): void {
  const { key, ...rest } = overrides;
  planView.raw = (rest.raw as Record<string, unknown> | undefined) ?? frameRaw;
  render(
    h(Properties, {
      key: key ?? "card",
      node: layoutNode("card", "frame"),
      raw: frameRaw,
      target: { screen: "login", node: "card", state: null },
      tokens,
      mode: "dark",
      ...rest,
    }),
    host,
  );
}

const wait = (ms = 0) => new Promise((resolve) => setTimeout(resolve, ms));

function input(testid: string): HTMLInputElement {
  const found = host.querySelector(`[data-testid="${testid}"]`);
  if (!found) throw new Error(`no ${testid}`);
  return found as HTMLInputElement;
}

async function type(testid: string, value: string): Promise<HTMLInputElement> {
  const field = input(testid);
  field.focus();
  field.value = value;
  field.dispatchEvent(new Event("input", { bubbles: true }));
  await wait();
  return field;
}

async function key(element: Element, name: string, init: KeyboardEventInit = {}): Promise<void> {
  element.dispatchEvent(new KeyboardEvent("keydown", { key: name, bubbles: true, cancelable: true, ...init }));
  await wait();
}

const sent = () => (send as unknown as ReturnType<typeof vi.fn>).mock.calls as [Record<string, unknown>[], string][];

describe("properties panel", () => {
  beforeEach(() => {
    resetStore();
    host = document.createElement("div");
    document.body.appendChild(host);
    vi.mocked(send).mockReset();
    vi.mocked(preview).mockReset();
    vi.mocked(cancelPreview).mockReset();
    vi.mocked(send).mockResolvedValue({ ok: true, projectRev: "p1", changed: [], fileRevs: {}, entry: null });
  });

  afterEach(async () => {
    render(null, host);
    await wait(20);
    host.remove();
  });

  it("padding_link_toggle_writes_all_four", async () => {
    mount();
    const top = await type("input-layout.padding.0", "16");
    await key(top, "Enter");
    expect(sent()).toHaveLength(1);
    expect(sent()[0][0]).toEqual([{ op: "node.set", screen: "login", id: "card", set: { "layout.padding": [16, 16, 16, 16] } }]);
    expect(sent()[0][1]).toBe("change padding of card");

    (host.querySelector('[data-testid="padding-link"]') as HTMLElement).click();
    await wait();
    const right = await type("input-layout.padding.1", "4");
    await key(right, "Enter");
    expect(sent()).toHaveLength(2);
    expect(sent()[1][0]).toEqual([{ op: "node.set", screen: "login", id: "card", set: { "layout.padding.1": 4 } }]);
  });

  it("sends nothing when a field did not change", async () => {
    mount();
    const gap = await type("input-layout.gap", "8");
    await key(gap, "Enter");
    gap.dispatchEvent(new FocusEvent("blur"));
    await wait();
    expect(send).not.toHaveBeenCalled();
    expect(input("input-layout.gap").value).toBe("8");
  });

  it("sends once on Enter and once more is not sent on the blur that follows", async () => {
    mount();
    const gap = await type("input-layout.gap", "12");
    await key(gap, "Enter");
    gap.dispatchEvent(new FocusEvent("blur"));
    await wait();
    expect(sent()).toHaveLength(1);
    expect(sent()[0][0]).toEqual([{ op: "node.set", screen: "login", id: "card", set: { "layout.gap": 12 } }]);
    expect(sent()[0][1]).toBe("change gap of card");
  });

  it("sends on blur", async () => {
    mount();
    const gap = await type("input-layout.gap", "20");
    gap.dispatchEvent(new FocusEvent("blur"));
    await wait();
    expect(sent()).toHaveLength(1);
  });

  it("previews while typing and Escape cancels the preview and restores the field", async () => {
    mount();
    const gap = await type("input-layout.gap", "30");
    await wait(40);
    expect(preview).toHaveBeenCalled();
    expect(vi.mocked(preview).mock.calls.at(-1)?.[0]).toEqual([
      { op: "node.set", screen: "login", id: "card", set: { "layout.gap": 30 } },
    ]);
    await key(gap, "Escape");
    expect(cancelPreview).toHaveBeenCalledTimes(1);
    expect(send).not.toHaveBeenCalled();
    expect(input("input-layout.gap").value).toBe("8");
  });

  it("arrow keys step by 1 or 8 with Shift and make one send after the last step", async () => {
    mount();
    const gap = input("input-layout.gap");
    gap.focus();
    await key(gap, "ArrowUp");
    await key(gap, "ArrowUp");
    await key(gap, "ArrowUp", { shiftKey: true });
    expect(input("input-layout.gap").value).toBe("18");
    expect(send).not.toHaveBeenCalled();
    await wait(450);
    expect(sent()).toHaveLength(1);
    expect(sent()[0][0]).toEqual([{ op: "node.set", screen: "login", id: "card", set: { "layout.gap": 18 } }]);
  });

  it("flushes a pending debounce to the node it was typed for when the selection changes", async () => {
    mount();
    const gap = input("input-layout.gap");
    gap.focus();
    await key(gap, "ArrowUp");
    expect(send).not.toHaveBeenCalled();
    mount({
      key: "other",
      node: layoutNode("other", "frame"),
      raw: { id: "other", type: "frame", layout: { mode: "row", gap: 2 } },
      target: { screen: "login", node: "other", state: null },
    });
    await wait();
    expect(sent()).toHaveLength(1);
    expect(sent()[0][0]).toEqual([{ op: "node.set", screen: "login", id: "card", set: { "layout.gap": 9 } }]);
    await wait(450);
    expect(sent()).toHaveLength(1);
    expect(input("input-layout.gap").value).toBe("2");
  });

  it("shows an invalid entry inline, announces it and sends nothing", async () => {
    mount();
    const gap = await type("input-layout.gap", "abc");
    await key(gap, "Enter");
    expect(send).not.toHaveBeenCalled();
    const alert = host.querySelector('[data-testid="error-layout.gap"]');
    expect(alert?.getAttribute("role")).toBe("alert");
    expect(alert?.textContent).toContain("Enter a number");
    expect(input("input-layout.gap").getAttribute("aria-invalid")).toBe("true");
    const width = await type("input-size.h", "-4");
    await key(width, "Enter");
    expect(host.querySelector('[data-testid="error-size.h"]')?.textContent).toContain("Enter 0 or more");
    expect(send).not.toHaveBeenCalled();
    await type("input-layout.gap", "9");
    expect(host.querySelector('[data-testid="error-layout.gap"]')).toBeNull();
  });

  it("shows a server refusal with its hint and path under the field and clears it on the next edit", async () => {
    vi.mocked(send).mockResolvedValue({
      ok: false,
      conflict: false,
      message: "change rejected: it would add 1 validation error(s)",
      code: "VALIDATION_FAILED",
      hint: "screens/login.json card.fill: token is not a color",
      details: { diagnostics: [{ at: "card.fill" }] },
    });
    mount();
    const gap = await type("input-layout.gap", "40");
    await key(gap, "Enter");
    await wait(10);
    const alert = host.querySelector('[data-testid="error-layout.gap"]');
    expect(alert?.textContent).toContain("change rejected");
    expect(alert?.textContent).toContain("token is not a color");
    expect(alert?.textContent).toContain("card.fill");
    expect(input("input-layout.gap").value).toBe("8");
    await type("input-layout.gap", "41");
    expect(host.querySelector('[data-testid="error-layout.gap"]')).toBeNull();
  });

  it("sends a select change at once and a reset as node.unset", async () => {
    mount();
    const align = input("select-layout.align") as unknown as HTMLSelectElement;
    align.value = "center";
    align.dispatchEvent(new Event("change", { bubbles: true }));
    await wait();
    expect(sent()[0][0]).toEqual([{ op: "node.set", screen: "login", id: "card", set: { "layout.align": "center" } }]);
    (host.querySelector('[data-testid="reset-layout.gap"]') as HTMLElement).click();
    await wait();
    expect(sent()[1][0]).toEqual([{ op: "node.unset", screen: "login", id: "card", keys: ["layout.gap"] }]);
    expect(sent()[1][1]).toBe("reset gap of card");
  });

  it("shows the token a field is bound to with its value for the current mode", () => {
    mount({ raw: { ...frameRaw, fill: "{color.primary}" } });
    const chip = host.querySelector('[data-testid="props-fill"] [data-testid="bound-token"]');
    expect(chip?.textContent).toContain("color.primary");
    expect(chip?.textContent).toContain("#60A5FA");
  });

  it("binds a color token with Enter in the picker and returns focus to its button", async () => {
    mount();
    const button = host.querySelector('[data-testid="token-button-fill"]') as HTMLButtonElement;
    button.focus();
    button.click();
    await wait(10);
    const filter = host.querySelector('[data-testid="token-filter"]') as HTMLInputElement;
    expect(document.activeElement).toBe(filter);
    expect([...host.querySelectorAll('[data-testid="token-option"]')].map((option) => option.getAttribute("data-token"))).toEqual([
      "color.brand",
      "color.primary",
      "color.surface",
    ]);
    filter.value = "prim";
    filter.dispatchEvent(new Event("input", { bubbles: true }));
    await wait();
    await key(filter, "Enter");
    expect(sent()).toHaveLength(1);
    expect(sent()[0][0]).toEqual([{ op: "node.set", screen: "login", id: "card", set: { fill: "{color.primary}" } }]);
    expect(sent()[0][1]).toBe("change fill of card");
    expect(host.querySelector('[data-testid="token-picker"]')).toBeNull();
    expect(document.activeElement).toBe(button);
  });

  it("closes the picker with Escape and returns focus to its button", async () => {
    mount();
    const button = host.querySelector('[data-testid="token-button-layout.gap"]') as HTMLButtonElement;
    button.focus();
    button.click();
    await wait();
    const filter = host.querySelector('[data-testid="token-filter"]') as HTMLInputElement;
    expect([...host.querySelectorAll('[data-testid="token-option"]')].map((option) => option.getAttribute("data-token"))).toEqual([
      "motion.fast",
      "opacity.half",
      "space.md",
      "space.sm",
      "weight.bold",
    ]);
    await key(filter, "Escape");
    expect(host.querySelector('[data-testid="token-picker"]')).toBeNull();
    expect(document.activeElement).toBe(button);
    expect(send).not.toHaveBeenCalled();
  });

  it("detaches a bound token by writing its resolved value for the current mode", async () => {
    mount({ raw: { ...frameRaw, fill: "{color.primary}" } });
    (host.querySelector('[data-testid="token-button-fill"]') as HTMLElement).click();
    await wait();
    (host.querySelector('[data-testid="token-detach"]') as HTMLElement).click();
    await wait();
    expect(sent()[0][0]).toEqual([{ op: "node.set", screen: "login", id: "card", set: { fill: "#60A5FA" } }]);
  });

  it("lists shadow tokens for an effect and appends the chosen one", async () => {
    mount();
    expect(host.querySelector('[data-testid="add-effect"]')).not.toBeNull();
    (host.querySelector('[data-testid="add-shadow-token"]') as HTMLElement).click();
    await wait();
    expect([...host.querySelectorAll('[data-testid="token-option"]')].map((option) => option.getAttribute("data-token"))).toEqual(["elevation.md"]);
    await key(host.querySelector('[data-testid="token-filter"]') as Element, "Enter");
    expect(sent()[0][0]).toEqual([{ op: "node.set", screen: "login", id: "card", set: { effects: ["{elevation.md}"] } }]);
    expect(sent()[0][1]).toBe("change effects of card");
  });

  it("writes an effect field by index and removes the last effect with node.unset", async () => {
    const entry = { type: "layer-blur", radius: 6 };
    mount({ raw: { ...frameRaw, effects: [entry] } });
    const radius = await type("input-effects.0.radius", "9");
    await key(radius, "Enter");
    expect(sent()[0][0]).toEqual([{ op: "node.set", screen: "login", id: "card", set: { "effects.0.radius": 9 } }]);
    (host.querySelector('[data-testid="remove-effect-0"]') as HTMLElement).click();
    await wait();
    expect(sent()[1][0]).toEqual([{ op: "node.unset", screen: "login", id: "card", keys: ["effects"] }]);
  });

  it("shows only the sections that apply to the node", () => {
    mount();
    const titles = () => [...host.querySelectorAll(".props-section h3")].map((node) => node.textContent);
    expect(titles()).toEqual(["Identity", "Layout", "Scroll", "Size", "Position", "Fill", "Stroke", "Radius", "Effects", "Visibility", "Motion", "Interaction", "Compare"]);
    expect(host.querySelector('[data-testid="input-layout.columns"]')).toBeNull();
    mount({ key: "t", node: layoutNode("t", "text"), raw: { id: "t", type: "text", text: "Hi" }, target: { screen: "login", node: "t", state: null } });
    expect(titles()).toEqual(["Identity", "Size", "Position", "Fill", "Effects", "Text", "Visibility", "Motion", "Interaction", "Compare"]);
    mount({ key: "root", node: layoutNode("root", "frame"), raw: { ...frameRaw, id: "root" }, isRoot: true, target: { screen: "login", node: "root", state: null } });
    expect(titles()).not.toContain("Position");
  });

  it("shows the grid fields only in grid mode", () => {
    mount({ raw: { ...frameRaw, layout: { mode: "grid", columns: 2 } } });
    expect(input("input-layout.columns").value).toBe("2");
    expect(host.querySelector('[data-testid="input-layout.rows"]')).not.toBeNull();
  });

  it("edits an instance by its variants and props and offers no layout, fill or text section", async () => {
    const raw = { id: "submit", type: "instance", component: "button", variant: { kind: "primary" }, props: { label: "Sign in" } };
    mount({ key: "submit", node: layoutNode("submit", "frame"), raw, component: buttonDoc, target: { screen: "login", node: "submit", state: null } });
    const titles = [...host.querySelectorAll(".props-section h3")].map((node) => node.textContent);
    expect(titles).toEqual(["Identity", "Size", "Position", "Visibility", "Motion", "Interaction", "Component", "Compare"]);
    const kind = input("select-variant.kind") as unknown as HTMLSelectElement;
    expect(kind.value).toBe(JSON.stringify("primary"));
    kind.value = JSON.stringify("secondary");
    kind.dispatchEvent(new Event("change", { bubbles: true }));
    await wait();
    expect(sent()[0][0]).toEqual([{ op: "node.set", screen: "login", id: "submit", set: { "variant.kind": "secondary" } }]);
    expect(sent()[0][1]).toBe("change kind variant of submit");
    const label = await type("input-props.label", "Go");
    await key(label, "Enter");
    expect(sent()[1][0]).toEqual([{ op: "node.set", screen: "login", id: "submit", set: { "props.label": "Go" } }]);
    const busy = input("check-props.busy");
    busy.checked = true;
    busy.dispatchEvent(new Event("change", { bubbles: true }));
    await wait();
    expect(sent()[2][0]).toEqual([{ op: "node.set", screen: "login", id: "submit", set: { "props.busy": true } }]);
  });

  it("holds a committed value until the project reloads and then follows the file", async () => {
    mount();
    const gap = await type("input-layout.gap", "12");
    await key(gap, "Enter");
    await wait(10);
    expect(input("input-layout.gap").value).toBe("12");
    project.value = { projectRev: "p2", manifest: {}, tokens: {}, screens: {}, components: {}, flows: null, files: {}, reports: [], imports: [], skipped: { reports: 0, imports: 0 } };
    await wait(10);
    expect(input("input-layout.gap").value).toBe("8");
  });

  it("keeps what the person is typing while the file changes underneath", async () => {
    mount();
    await type("input-layout.gap", "33");
    mount({ raw: { ...frameRaw, layout: { ...frameRaw.layout, gap: 50 } } });
    await wait();
    expect(input("input-layout.gap").value).toBe("33");
    expect(input("input-layout.padding.0").value).toBe("24");
    mount({ raw: { ...frameRaw, layout: { ...frameRaw.layout, padding: [10, 10, 10, 10] } } });
    await wait();
    expect(input("input-layout.padding.0").value).toBe("10");
  });

  it("refuses a token of the wrong type typed into a field, keeping the input and sending nothing", async () => {
    mount({ raw: { ...frameRaw, fill: "#222222" } });
    const fill = await type("input-fill", "{space.md}");
    expect(host.querySelector('[data-testid="input-fill"]')).toBe(fill);
    await key(fill, "Enter");
    expect(send).not.toHaveBeenCalled();
    expect(host.querySelector('[data-testid="error-fill"]')?.textContent).toContain("space.md is a dimension token, but this field needs a color token");
    const gap = await type("input-layout.gap", "{color.primary}");
    await key(gap, "Enter");
    expect(host.querySelector('[data-testid="error-layout.gap"]')?.textContent).toContain("color.primary is a color token");
    expect(send).not.toHaveBeenCalled();
  });

  it("keeps the contrast of the panel text at 4.5 to 1 or more", () => {
    const channel = (value: number) => {
      const unit = value / 255;
      return unit <= 0.03928 ? unit / 12.92 : ((unit + 0.055) / 1.055) ** 2.4;
    };
    const luminance = (hex: string) => {
      const n = parseInt(hex.slice(1), 16);
      return 0.2126 * channel((n >> 16) & 255) + 0.7152 * channel((n >> 8) & 255) + 0.0722 * channel(n & 255);
    };
    const ratio = (a: string, b: string) => {
      const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
      return (hi + 0.05) / (lo + 0.05);
    };
    const css = readFileSync(join(process.cwd(), "src", "theme.css"), "utf8");
    const colour = (name: string, theme: 1 | 2) => new RegExp(`--${name}:\\s*light-dark\\((#[0-9A-Fa-f]{6}), (#[0-9A-Fa-f]{6})\\)`).exec(css)![theme];
    for (const theme of [1, 2] as const) {
      for (const ink of ["text", "text-2", "error", "accent", "warn", "info", "pass"]) {
        for (const ground of ["bg-panel", "bg-raised", "bg-hover"]) {
          expect(ratio(colour(ink, theme), colour(ground, theme)), `${ink} on ${ground}, ${theme === 1 ? "light" : "dark"}`).toBeGreaterThanOrEqual(4.5);
        }
      }
      expect(ratio(colour("text-2", theme), colour("bg-active", theme))).toBeGreaterThanOrEqual(4.5);
      expect(ratio(colour("primary-text", theme), colour("primary", theme))).toBeGreaterThanOrEqual(4.5);
      expect(ratio(colour("ring", theme), colour("bg-panel", theme))).toBeGreaterThanOrEqual(3);
    }
  });

  it("is read only while a screen state is being viewed", () => {
    mount({ target: { screen: "login", node: "card", state: "error" } });
    expect(host.querySelector('[data-testid="properties-readonly"]')).not.toBeNull();
    expect((host.querySelector(".properties-fields") as HTMLFieldSetElement).disabled).toBe(true);
  });

  it("gives every input a programmatic label", () => {
    mount({ raw: { ...frameRaw, effects: [{ type: "layer-blur", radius: 4 }], stroke: { color: "{color.primary}", width: 1 } } });
    const unnamed = [...host.querySelectorAll("input, select, textarea")].filter((control) => {
      const element = control as HTMLInputElement;
      const label = element.id ? host.querySelector(`label[for="${element.id}"]`) : null;
      return !label && !element.getAttribute("aria-label") && !element.getAttribute("aria-labelledby");
    });
    expect(unnamed.map((control) => control.getAttribute("data-testid"))).toEqual([]);
  });
});

function click(testid: string): void {
  const found = host.querySelector(`[data-testid="${testid}"]`);
  if (!found) throw new Error(`no ${testid}`);
  (found as HTMLElement).click();
}

async function choose(testid: string, value: string): Promise<void> {
  const select = input(testid) as unknown as HTMLSelectElement;
  select.value = value;
  select.dispatchEvent(new Event("change", { bubbles: true }));
  await wait();
}

async function commitText(testid: string, value: string): Promise<void> {
  const field = await type(testid, value);
  await key(field, "Enter");
}

const exists = (testid: string) => host.querySelector(`[data-testid="${testid}"]`) !== null;

const batchAt = (index: number) => sent()[index][0];
const labelAt = (index: number) => sent()[index][1];
const setOp = (id: string, values: Record<string, unknown>) => ({ op: "node.set", screen: "login", id, set: values });
const unsetOp = (id: string, keys: string[]) => ({ op: "node.unset", screen: "login", id, keys });

describe("properties panel reset and removal controls", () => {
  beforeEach(() => {
    resetStore();
    host = document.createElement("div");
    document.body.appendChild(host);
    vi.mocked(send).mockReset();
    vi.mocked(preview).mockReset();
    vi.mocked(cancelPreview).mockReset();
    vi.mocked(send).mockResolvedValue({ ok: true, projectRev: "p1", changed: [], fileRevs: {}, entry: null });
  });

  afterEach(async () => {
    render(null, host);
    await wait(20);
    host.remove();
  });

  it("resets the linked padding with one control named for the whole padding", async () => {
    mount();
    expect(host.querySelector('[data-testid="reset-layout.padding"]')?.getAttribute("aria-label")).toBe("Reset padding");
    expect(exists("reset-layout.padding.0")).toBe(false);
    click("reset-layout.padding");
    await wait();
    expect(batchAt(0)).toEqual([unsetOp("card", ["layout.padding"])]);
    expect(labelAt(0)).toBe("reset padding of card");
  });

  it("resets one side of an unlinked padding to zero and leaves the others", async () => {
    mount({ raw: { ...frameRaw, layout: { ...frameRaw.layout, padding: [4, 8, 4, 8] } } });
    expect(host.querySelector('[data-testid="reset-layout.padding.1"]')?.getAttribute("aria-label")).toBe("Reset padding right");
    click("reset-layout.padding.1");
    await wait();
    expect(batchAt(0)).toEqual([setOp("card", { "layout.padding.1": 0 })]);
    expect(labelAt(0)).toBe("reset padding of card");
  });

  it("resets one corner of the radius to zero and the whole radius with its own control", async () => {
    mount({ raw: { ...frameRaw, radius: [4, 8, 4, 8] } });
    click("reset-radius.1");
    await wait();
    expect(batchAt(0)).toEqual([setOp("card", { "radius.1": 0 })]);
    expect(labelAt(0)).toBe("reset radius of card");
    click("reset-radius");
    await wait();
    expect(batchAt(1)).toEqual([unsetOp("card", ["radius"])]);
    expect(host.querySelector('[data-testid="reset-radius"]')?.getAttribute("aria-label")).toBe("Reset radius");
  });

  it("offers a reset for a radius that was set to unequal corners while the panel shows one field", async () => {
    mount({ raw: { ...frameRaw, radius: [4, 8, 4, 8] } });
    click("radius-corners");
    await wait();
    expect(exists("input-radius")).toBe(true);
    expect(exists("reset-radius")).toBe(true);
  });

  it("resets position x and y one at a time without touching the other axis", async () => {
    mount({ raw: { ...frameRaw, position: { x: 12, y: 30 } } });
    click("reset-position.x");
    await wait();
    expect(batchAt(0)).toEqual([setOp("card", { "position.x": 0 })]);
    expect(labelAt(0)).toBe("reset x of card");
    click("reset-position.y");
    await wait();
    expect(batchAt(1)).toEqual([setOp("card", { "position.y": 0 })]);
    expect(labelAt(1)).toBe("reset y of card");
  });

  it("removes the whole position only with a control that says so", async () => {
    mount({ raw: { ...frameRaw, position: { x: 12, y: 30, absolute: true } } });
    const remove = host.querySelector('[data-testid="remove-position"]');
    expect(remove?.textContent).toContain("Remove position");
    click("remove-position");
    await wait();
    expect(sent()).toHaveLength(1);
    expect(batchAt(0)).toEqual([unsetOp("card", ["position"])]);
    expect(labelAt(0)).toBe("remove position of card");
  });

  it("resets each constraint on its own and removes both only with the control that says so", async () => {
    mount({ raw: { ...frameRaw, constraints: { h: "center", v: "bottom" } } });
    click("reset-constraints.h");
    await wait();
    expect(batchAt(0)).toEqual([setOp("card", { "constraints.h": "left" })]);
    click("reset-constraints.v");
    await wait();
    expect(batchAt(1)).toEqual([setOp("card", { "constraints.v": "top" })]);
    await choose("select-constraints.h", "");
    expect(batchAt(2)).toEqual([setOp("card", { "constraints.h": "left" })]);
    click("remove-constraints");
    await wait();
    expect(batchAt(3)).toEqual([unsetOp("card", ["constraints"])]);
    expect(labelAt(3)).toBe("remove constraints of card");
  });

  it("names the layout mode that removes the layout for what it does and sends one op", async () => {
    mount();
    const select = input("select-layout.mode") as unknown as HTMLSelectElement;
    const labels = [...select.options].map((option) => option.textContent);
    expect(labels).toContain("Remove layout");
    expect(labels).toContain("Free (absolute children)");
    expect(labels).not.toContain("None");
    await choose("select-layout.mode", "");
    expect(sent()).toHaveLength(1);
    expect(batchAt(0)).toEqual([unsetOp("card", ["layout"])]);
    expect(labelAt(0)).toBe("remove layout of card");
  });

  it("resets the gradient angle to its default and a stroke field to its own default", async () => {
    mount({
      raw: {
        ...frameRaw,
        fill: { type: "linear", angle: 90, stops: [{ at: 0, color: "#111111" }, { at: 1, color: "#FFFFFF" }] },
        stroke: { color: "#FF0000", width: 4, align: "outside", dash: [4, 2] },
      },
    });
    click("reset-fill.angle");
    await wait();
    expect(batchAt(0)).toEqual([setOp("card", { "fill.angle": 180 })]);
    click("reset-stroke.color");
    click("reset-stroke.width");
    click("reset-stroke.align");
    click("reset-stroke.dash");
    await wait();
    expect(batchAt(1)).toEqual([setOp("card", { "stroke.color": "#000000" })]);
    expect(batchAt(2)).toEqual([setOp("card", { "stroke.width": 1 })]);
    expect(batchAt(3)).toEqual([unsetOp("card", ["stroke.align"])]);
    expect(batchAt(4)).toEqual([unsetOp("card", ["stroke.dash"])]);
  });

  it("resets a field of the second effect by its index and keeps the first effect out of the batch", async () => {
    const shadow = { type: "drop-shadow", x: 0, y: 2, blur: 6, spread: 0, color: "#00000033" };
    mount({ raw: { ...frameRaw, effects: [shadow, { type: "inner-shadow", x: 3, y: 5, blur: 12, spread: 2, color: "#FF000080" }, { type: "layer-blur", radius: 9 }] } });
    click("reset-effects.1.x");
    click("reset-effects.1.y");
    click("reset-effects.1.blur");
    click("reset-effects.1.spread");
    click("reset-effects.1.color");
    click("reset-effects.2.radius");
    await wait();
    expect(batchAt(0)).toEqual([setOp("card", { "effects.1.x": 0 })]);
    expect(batchAt(1)).toEqual([setOp("card", { "effects.1.y": 4 })]);
    expect(batchAt(2)).toEqual([setOp("card", { "effects.1.blur": 8 })]);
    expect(batchAt(3)).toEqual([setOp("card", { "effects.1.spread": 0 })]);
    expect(batchAt(4)).toEqual([setOp("card", { "effects.1.color": "#00000033" })]);
    expect(batchAt(5)).toEqual([setOp("card", { "effects.2.radius": 4 })]);
  });

  it("gives every reset and removal control a name that says what it removes", () => {
    mount({
      raw: {
        ...frameRaw,
        position: { x: 1, y: 2 },
        constraints: { h: "center", v: "bottom" },
        stroke: { color: "#FF0000", width: 4 },
        layout: { ...frameRaw.layout, padding: [4, 8, 4, 8] },
      },
    });
    const names = [...host.querySelectorAll(".reset-button, [data-testid^='remove-']")].map(
      (control) => control.getAttribute("aria-label") ?? control.textContent,
    );
    expect(names).toContain("Reset x");
    expect(names).toContain("Reset y");
    expect(names).toContain("Reset constraint h");
    expect(names).toContain("Reset padding top");
    expect(names).toContain("Remove position");
    expect(names).toContain("Remove constraints");
    expect(names).toContain("Remove stroke");
    expect(names.filter((name) => /^reset position$/i.test(String(name)))).toEqual([]);
    for (const name of names) expect(String(name).trim(), "unnamed control").not.toBe("");
  });
});

describe("properties panel token types and refusals", () => {
  beforeEach(() => {
    resetStore();
    host = document.createElement("div");
    document.body.appendChild(host);
    vi.mocked(send).mockReset();
    vi.mocked(preview).mockReset();
    vi.mocked(cancelPreview).mockReset();
    vi.mocked(send).mockResolvedValue({ ok: true, projectRev: "p1", changed: [], fileRevs: {}, entry: null });
  });

  afterEach(async () => {
    render(null, host);
    await wait(20);
    host.remove();
    delete (Element.prototype as { scrollIntoView?: unknown }).scrollIntoView;
  });

  it("accepts for a numeric field the same token types as the server", () => {
    const source = readFileSync(join(process.cwd(), "..", "crates", "protodactyl-model", "src", "validate.rs"), "utf8");
    const block = /const NUMERIC_TYPES: \[TokenType; \d+\] = \[([^\]]*)\]/.exec(source);
    expect(block).not.toBeNull();
    const server = [...block![1].matchAll(/TokenType::(\w+)/g)].map((match) => match[1][0].toLowerCase() + match[1].slice(1));
    expect(ACCEPTED_TOKEN_TYPES.dimension).toEqual(server);
    expect(ACCEPTED_TOKEN_TYPES.color).toEqual(["color"]);
    expect(ACCEPTED_TOKEN_TYPES.typography).toEqual(["typography"]);
    expect(ACCEPTED_TOKEN_TYPES.shadow).toEqual(["shadow"]);
  });

  it("lets a person bind a number, font weight or duration token to a dimension field", async () => {
    mount();
    for (const reference of ["{opacity.half}", "{weight.bold}", "{motion.fast}"]) {
      vi.mocked(send).mockClear();
      const gap = await type("input-layout.gap", reference);
      await key(gap, "Enter");
      await wait(10);
      expect(sent()[0][0]).toEqual([setOp("card", { "layout.gap": reference })]);
      expect(host.querySelector('[data-testid="error-layout.gap"]')).toBeNull();
      render(null, host);
      await wait(20);
      mount();
    }
  });

  it("still blocks a token of another kind in the form and names the types the field takes", async () => {
    mount();
    const gap = await type("input-layout.gap", "{color.primary}");
    await key(gap, "Enter");
    expect(send).not.toHaveBeenCalled();
    expect(host.querySelector('[data-testid="error-layout.gap"]')?.textContent).toContain("dimension, number, fontWeight or duration");
  });

  it("offers no token for opacity", () => {
    mount();
    expect(exists("token-button-opacity")).toBe(false);
  });

  it("shows the message and hint of the server diagnostic under the field it names", async () => {
    vi.mocked(send).mockResolvedValue({
      ok: false,
      conflict: false,
      message: "change rejected: it would add 1 validation error(s)",
      code: "VALIDATION_FAILED",
      hint: "this hint of the top level error is not the one to show",
      details: {
        diagnostics: [
          {
            severity: "error",
            code: "INVALID_VALUE",
            file: "screens/login.json",
            at: "card.layout.padding[2]",
            message: "layout.padding[2] of login/card is bound to {color.primary}, a color token; layout.padding[2] takes a dimension token",
            hint: "use a dimension token such as {space.md}",
            details: { node: "login/card", field: "layout.padding[2]", token: "color.primary", tokenType: "color", expected: ["dimension", "number", "fontWeight", "duration"] },
          },
        ],
      },
    });
    mount();
    const gap = await type("input-layout.gap", "40");
    await key(gap, "Enter");
    await wait(10);
    const alert = host.querySelector('[data-testid="error-layout.padding.2"]');
    expect(alert?.textContent).toContain("is bound to {color.primary}, a color token");
    expect(alert?.textContent).toContain("use a dimension token such as {space.md}");
    expect(alert?.textContent).not.toContain("change rejected");
    expect(alert?.textContent).not.toContain("at card.");
    expect(host.querySelector('[data-testid="error-layout.gap"]')).toBeNull();
  });

  it("falls back to the edited field when the diagnostic names a field with no row", async () => {
    vi.mocked(send).mockResolvedValue({
      ok: false,
      conflict: false,
      message: "change rejected: it would add 1 validation error(s)",
      code: "VALIDATION_FAILED",
      hint: null,
      details: { diagnostics: [{ at: "card.layout.gap", message: "gap refused", hint: "try another token", details: { field: "layout.nothing", node: "login/card" } }] },
    });
    mount();
    const gap = await type("input-layout.gap", "40");
    await key(gap, "Enter");
    await wait(10);
    const alert = host.querySelector('[data-testid="error-layout.gap"]');
    expect(alert?.textContent).toContain("gap refused");
    expect(alert?.textContent).toContain("try another token");
  });

  it("scrolls the keyboard-highlighted option into view and binds the one that is highlighted", async () => {
    const scroll = vi.fn();
    (Element.prototype as { scrollIntoView?: unknown }).scrollIntoView = scroll;
    const palette: Record<string, unknown> = {};
    for (let index = 0; index < 30; index += 1) {
      palette[`c${String(index).padStart(2, "0")}`] = { $value: `#${index.toString(16).padStart(2, "0")}0000` };
    }
    mount({ tokens: { $modes: ["light"], color: { $type: "color", ...palette } } });
    click("token-button-fill");
    await wait();
    const filter = host.querySelector('[data-testid="token-filter"]') as HTMLInputElement;
    expect(host.querySelectorAll('[data-testid="token-option"]').length).toBe(30);
    for (let step = 0; step < 12; step += 1) await key(filter, "ArrowDown");
    const last = scroll.mock.contexts.at(-1) as HTMLElement;
    expect(last.getAttribute("data-token")).toBe("color.c12");
    expect(scroll.mock.calls.at(-1)?.[0]).toEqual({ block: "nearest" });
    await key(filter, "Enter");
    expect(batchAt(0)).toEqual([setOp("card", { fill: "{color.c12}" })]);
  });
});

describe("properties panel write paths", () => {
  beforeEach(() => {
    resetStore();
    host = document.createElement("div");
    document.body.appendChild(host);
    vi.mocked(send).mockReset();
    vi.mocked(preview).mockReset();
    vi.mocked(cancelPreview).mockReset();
    vi.mocked(send).mockResolvedValue({ ok: true, projectRev: "p1", changed: [], fileRevs: {}, entry: null });
  });

  afterEach(async () => {
    render(null, host);
    await wait(20);
    host.remove();
  });

  const gradient = {
    type: "linear",
    angle: 90,
    stops: [
      { at: 0, color: "#111111" },
      { at: 0.5, color: "#777777" },
      { at: 1, color: "#FFFFFF" },
    ],
  };

  it("edits the colour and the position of a gradient stop by its index", async () => {
    mount({ raw: { ...frameRaw, fill: gradient } });
    await commitText("input-fill.stops.1.color", "#ff0000");
    expect(batchAt(0)).toEqual([setOp("card", { "fill.stops.1.color": "#FF0000" })]);
    await commitText("input-fill.stops.2.at", "0.9");
    expect(batchAt(1)).toEqual([setOp("card", { "fill.stops.2.at": 0.9 })]);
    await commitText("input-fill.angle", "45");
    expect(batchAt(2)).toEqual([setOp("card", { "fill.angle": 45 })]);
  });

  it("adds a stop at the end and removes the middle one with the others in their order", async () => {
    mount({ raw: { ...frameRaw, fill: gradient } });
    click("add-stop");
    await wait();
    expect(batchAt(0)).toEqual([setOp("card", { "fill.stops": [...gradient.stops, { at: 1, color: "#FFFFFF" }] })]);
    click("remove-stop-1");
    await wait();
    expect(batchAt(1)).toEqual([setOp("card", { "fill.stops": [gradient.stops[0], gradient.stops[2]] })]);
  });

  it("carries the first colour and the stops across a change of fill kind", async () => {
    mount({ raw: { ...frameRaw, fill: "#222222" } });
    await choose("select-fill.kind", "linear");
    expect(batchAt(0)).toEqual([setOp("card", { fill: { type: "linear", angle: 180, stops: [{ at: 0, color: "#222222" }, { at: 1, color: "#FFFFFF" }] } })]);
    mount({ raw: { ...frameRaw, fill: gradient } });
    await wait();
    await choose("select-fill.kind", "radial");
    expect(batchAt(1)).toEqual([setOp("card", { fill: { type: "radial", stops: gradient.stops } })]);
    await choose("select-fill.kind", "solid");
    expect(batchAt(2)).toEqual([setOp("card", { fill: "#111111" })]);
    await choose("select-fill.kind", "none");
    expect(batchAt(3)).toEqual([unsetOp("card", ["fill"])]);
  });

  it("writes one corner of a scalar radius as the whole array and one corner of an array by index", async () => {
    mount({ raw: { ...frameRaw, radius: 8 } });
    click("radius-corners");
    await wait();
    await commitText("input-radius.2", "4");
    expect(batchAt(0)).toEqual([setOp("card", { radius: [8, 8, 4, 8] })]);
    mount({ raw: { ...frameRaw, radius: [8, 8, 4, 8] } });
    await wait();
    await commitText("input-radius.0", "2");
    expect(batchAt(1)).toEqual([setOp("card", { "radius.0": 2 })]);
  });

  it("changes a size mode from fixed to hug without keeping the number and back to fixed with the box", async () => {
    mount({ raw: { ...frameRaw, size: { w: 200, h: 120 } } });
    expect(input("input-size.w").value).toBe("200");
    await choose("select-size.w", "hug");
    expect(batchAt(0)).toEqual([setOp("card", { "size.w": "hug" })]);
    mount({ raw: { ...frameRaw, size: { w: "hug", h: 120 } } });
    await wait();
    expect(input("input-size.w").disabled).toBe(true);
    expect(input("input-size.w").value).toBe("");
    await choose("select-size.w", "fixed");
    expect(batchAt(1)).toEqual([setOp("card", { "size.w": 200 })]);
    await choose("select-size.w", "");
    expect(batchAt(2)).toEqual([unsetOp("card", ["size.w"])]);
    await choose("select-size.w", "fill");
    expect(batchAt(3)).toEqual([setOp("card", { "size.w": "fill" })]);
  });

  const textProps = (style: unknown) => ({
    key: "t",
    node: layoutNode("t", "text"),
    raw: { id: "t", type: "text", text: "Hi", style },
    target: { screen: "login", node: "t", state: null } as EditTarget,
  });

  it("edits the inline text style one field at a time", async () => {
    mount(textProps({ fontFamily: "Inter", fontSize: 16 }));
    await commitText("input-style.fontSize", "18");
    expect(batchAt(0)).toEqual([setOp("t", { "style.fontSize": 18 })]);
    await commitText("input-style.fontFamily", "Roboto");
    expect(batchAt(1)).toEqual([setOp("t", { "style.fontFamily": "Roboto" })]);
    await choose("select-style.fontWeight", "700");
    expect(batchAt(2)).toEqual([setOp("t", { "style.fontWeight": 700 })]);
    click("reset-style.fontSize");
    await wait();
    expect(batchAt(3)).toEqual([unsetOp("t", ["style.fontSize"])]);
    expect(labelAt(3)).toBe("reset text style of t");
  });

  it("writes the values of a typography token when it is detached", async () => {
    mount(textProps("{type.headline}"));
    click("token-button-style");
    await wait();
    click("token-detach");
    await wait();
    expect(batchAt(0)).toEqual([setOp("t", { style: { fontFamily: "Inter", fontSize: 24, fontWeight: 700, lineHeight: 32 } })]);
  });

  it("writes the layers of a shadow token in place when it is detached", async () => {
    const first = { type: "layer-blur", radius: 3 };
    mount({ raw: { ...frameRaw, effects: [first, "{elevation.md}"] } });
    click("token-button-effects.1");
    await wait();
    click("token-detach");
    await wait();
    expect(batchAt(0)).toEqual([
      setOp("card", { effects: [first, { type: "drop-shadow", x: 0, y: 4, blur: 8, spread: 0, color: "#00000033" }] }),
    ]);
  });

  it("edits every stroke field and adds and removes the stroke as a whole", async () => {
    mount({ raw: { ...frameRaw, stroke: { color: "#000000", width: 1 } } });
    await commitText("input-stroke.color", "#ff0000");
    expect(batchAt(0)).toEqual([setOp("card", { "stroke.color": "#FF0000" })]);
    await commitText("input-stroke.width", "3");
    expect(batchAt(1)).toEqual([setOp("card", { "stroke.width": 3 })]);
    await choose("select-stroke.align", "outside");
    expect(batchAt(2)).toEqual([setOp("card", { "stroke.align": "outside" })]);
    await commitText("input-stroke.dash", "4, 2");
    expect(batchAt(3)).toEqual([setOp("card", { "stroke.dash": [4, 2] })]);
    click("remove-stroke");
    await wait();
    expect(batchAt(4)).toEqual([unsetOp("card", ["stroke"])]);
    expect(labelAt(4)).toBe("remove stroke of card");
    mount({ raw: frameRaw });
    await wait();
    click("add-stroke");
    await wait();
    expect(batchAt(5)).toEqual([setOp("card", { stroke: { color: "#000000", width: 1 } })]);
  });

  it("clears the dash with an empty entry", async () => {
    mount({ raw: { ...frameRaw, stroke: { color: "#000000", width: 1, dash: [4, 2] } } });
    await commitText("input-stroke.dash", "");
    expect(batchAt(0)).toEqual([unsetOp("card", ["stroke.dash"])]);
  });

  it("refuses a stroke dash that is not a list of positive numbers and sends nothing", async () => {
    mount({ raw: { ...frameRaw, stroke: { color: "#000000", width: 1 } } });
    for (const bad of ["none", "4 x", "4 -2", "0 0", "4 0", "1e"]) {
      await commitText("input-stroke.dash", bad);
      expect(host.querySelector('[data-testid="error-stroke.dash"]')?.textContent, bad).toContain("positive");
    }
    expect(send).not.toHaveBeenCalled();
    await commitText("input-stroke.dash", "4 2 1");
    expect(batchAt(0)).toEqual([setOp("card", { "stroke.dash": [4, 2, 1] })]);
  });

  const shadow = { type: "drop-shadow", x: 0, y: 2, blur: 6, spread: 0, color: "#00000033" };
  const blur = { type: "layer-blur", radius: 6 };

  it("edits the second of two effects by its index and leaves the first out of the write", async () => {
    mount({ raw: { ...frameRaw, effects: [shadow, blur] } });
    await commitText("input-effects.1.radius", "9");
    expect(batchAt(0)).toEqual([setOp("card", { "effects.1.radius": 9 })]);
    await choose("select-effects.1.type", "background-blur");
    expect(batchAt(1)).toEqual([setOp("card", { "effects.1": { type: "background-blur", radius: 6 } })]);
    await choose("select-effects.0.type", "inner-shadow");
    expect(batchAt(2)).toEqual([setOp("card", { "effects.0": { ...shadow, type: "inner-shadow" } })]);
  });

  it("removes the second of two effects and writes the first back exactly as it was", async () => {
    mount({ raw: { ...frameRaw, effects: [shadow, blur] } });
    click("remove-effect-1");
    await wait();
    const written = (batchAt(0)[0] as { set: { effects: unknown[] } }).set.effects;
    expect(written).toEqual([shadow]);
    expect(JSON.stringify(written[0])).toBe(JSON.stringify(shadow));
    expect(batchAt(0)).toHaveLength(1);
    mount({ raw: { ...frameRaw, effects: [blur] } });
    await wait();
    click("remove-effect-0");
    await wait();
    expect(batchAt(1)).toEqual([unsetOp("card", ["effects"])]);
  });

  it("writes a number prop of an instance as a number and resets it", async () => {
    const doc: ComponentDoc = { props: { count: { type: "number", default: 1 } } };
    mount({
      key: "submit",
      node: layoutNode("submit", "frame"),
      raw: { id: "submit", type: "instance", component: "badge", props: { count: 2 } },
      component: doc,
      target: { screen: "login", node: "submit", state: null },
    });
    await commitText("input-props.count", "3");
    expect(batchAt(0)).toEqual([setOp("submit", { "props.count": 3 })]);
    expect(typeof (batchAt(0)[0] as { set: Record<string, unknown> }).set["props.count"]).toBe("number");
    click("reset-props.count");
    await wait();
    expect(batchAt(1)).toEqual([unsetOp("submit", ["props.count"])]);
    expect(labelAt(1)).toBe("reset count prop of submit");
  });

  it("offers a default option for a variant axis the instance does not set", async () => {
    mount({
      key: "submit",
      node: layoutNode("submit", "frame"),
      raw: { id: "submit", type: "instance", component: "button", variant: { kind: "ghost" } },
      component: buttonDoc,
      target: { screen: "login", node: "submit", state: null },
    });
    const disabled = input("select-variant.disabled") as unknown as HTMLSelectElement;
    expect([...disabled.options].map((option) => option.textContent)).toEqual(["Default", "false", "true"]);
    expect(disabled.value).toBe("");
    const kind = input("select-variant.kind") as unknown as HTMLSelectElement;
    expect(kind.value).toBe(JSON.stringify("ghost"));
  });

  it("lets the padding link follow the file instead of keeping a stale choice", async () => {
    mount({ raw: { ...frameRaw, layout: { ...frameRaw.layout, padding: [8, 8, 8, 8] } } });
    expect(host.querySelector('[data-testid="padding-link"]')?.getAttribute("aria-pressed")).toBe("true");
    mount({ raw: { ...frameRaw, layout: { ...frameRaw.layout, padding: [8, 4, 8, 4] } } });
    await wait();
    expect(host.querySelector('[data-testid="padding-link"]')?.getAttribute("aria-pressed")).toBe("false");
  });
});

describe("properties panel pins of the existing write paths", () => {
  beforeEach(() => {
    resetStore();
    host = document.createElement("div");
    document.body.appendChild(host);
    vi.mocked(send).mockReset();
    vi.mocked(preview).mockReset();
    vi.mocked(cancelPreview).mockReset();
    vi.mocked(send).mockResolvedValue({ ok: true, projectRev: "p1", changed: [], fileRevs: {}, entry: null });
  });

  afterEach(async () => {
    render(null, host);
    await wait(20);
    host.remove();
  });

  const textRaw = { id: "title", type: "text", text: "Hello" };
  const mountText = (extra: Record<string, unknown> = {}) =>
    mount({ key: "title", node: layoutNode("title", "text"), raw: { ...textRaw, ...extra }, target: { screen: "login", node: "title", state: null } });
  const mountPlain = (extra: Record<string, unknown> = {}) => mount({ raw: { id: "card", type: "frame", ...extra } });

  it("writes layout.justify as one node.set", async () => {
    mount();
    await choose("select-layout.justify", "space-between");
    expect(batchAt(0)).toEqual([setOp("card", { "layout.justify": "space-between" })]);
    expect(labelAt(0)).toBe("change justify of card");
  });

  it("writes clip as one node.set of a boolean", async () => {
    mount();
    const clip = input("check-clip");
    clip.checked = true;
    clip.dispatchEvent(new Event("change", { bubbles: true }));
    await wait();
    expect(batchAt(0)).toEqual([setOp("card", { clip: true })]);
    expect(labelAt(0)).toBe("change clip of card");
  });

  it("writes the text alignment as one node.set", async () => {
    mountText();
    await choose("select-align", "center");
    expect(batchAt(0)).toEqual([setOp("title", { align: "center" })]);
    expect(labelAt(0)).toBe("change text alignment of title");
  });

  it("writes max lines as a whole number", async () => {
    mountText();
    await commitText("input-maxLines", "2");
    expect(batchAt(0)).toEqual([setOp("title", { maxLines: 2 })]);
    expect(labelAt(0)).toBe("change max lines of title");
  });

  it("writes the text overflow as one node.set", async () => {
    mountText();
    await choose("select-overflow", "ellipsis");
    expect(batchAt(0)).toEqual([setOp("title", { overflow: "ellipsis" })]);
    expect(labelAt(0)).toBe("change text overflow of title");
  });

  it("creates the whole position on the first write of x and of y", async () => {
    mountPlain();
    await commitText("input-position.x", "5");
    expect(batchAt(0)).toEqual([setOp("card", { position: { x: 5, y: 0 } })]);
    expect(labelAt(0)).toBe("change position of card");
    await commitText("input-position.y", "7");
    expect(batchAt(1)).toEqual([setOp("card", { position: { x: 0, y: 7 } })]);
    expect(labelAt(1)).toBe("change position of card");
  });

  it("creates the whole position on the first write of absolute and writes the key after that", async () => {
    mountPlain();
    const absolute = input("check-position.absolute");
    absolute.checked = true;
    absolute.dispatchEvent(new Event("change", { bubbles: true }));
    await wait();
    expect(batchAt(0)).toEqual([setOp("card", { position: { x: 0, y: 0, absolute: true } })]);
    expect(labelAt(0)).toBe("change position of card");
    mountPlain({ position: { x: 3, y: 4 } });
    await wait();
    const next = input("check-position.absolute");
    next.checked = true;
    next.dispatchEvent(new Event("change", { bubbles: true }));
    await wait();
    expect(batchAt(1)).toEqual([setOp("card", { "position.absolute": true })]);
  });

  it("creates the whole constraints object on the first write of either axis", async () => {
    mountPlain();
    await choose("select-constraints.h", "right");
    expect(batchAt(0)).toEqual([setOp("card", { constraints: { h: "right", v: "top" } })]);
    expect(labelAt(0)).toBe("change constraints of card");
    await choose("select-constraints.v", "bottom");
    expect(batchAt(1)).toEqual([setOp("card", { constraints: { h: "left", v: "bottom" } })]);
    expect(labelAt(1)).toBe("change constraints of card");
  });

  it("adds a new effect of the chosen kind after the ones the node has", async () => {
    mount({ raw: { ...frameRaw, effects: [{ type: "layer-blur", radius: 6 }] } });
    await choose("add-effect", "drop-shadow");
    expect(batchAt(0)).toEqual([
      setOp("card", {
        effects: [
          { type: "layer-blur", radius: 6 },
          { type: "drop-shadow", x: 0, y: 4, blur: 8, spread: 0, color: "#00000033" },
        ],
      }),
    ]);
    expect(labelAt(0)).toBe("change effects of card");
  });

  it("adds a shadow token as a string entry after the existing effects", async () => {
    mount({ raw: { ...frameRaw, effects: [{ type: "layer-blur", radius: 6 }] } });
    click("add-shadow-token");
    await wait();
    await key(host.querySelector('[data-testid="token-filter"]') as Element, "Enter");
    expect(batchAt(0)).toEqual([setOp("card", { effects: [{ type: "layer-blur", radius: 6 }, "{elevation.md}"] })]);
    expect(labelAt(0)).toBe("change effects of card");
  });
});
