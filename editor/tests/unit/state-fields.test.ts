import { h, render } from "preact";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { type EditTarget, type FieldChange, resetElementKey, setSide } from "../../src/edit-target";
import { EffectsSection } from "../../src/panels/properties/effects";
import { FillSection } from "../../src/panels/properties/fill";
import { Panel, type PanelContext } from "../../src/panels/properties/context";
import { ResetButton, Row, SelectField, unsetOf } from "../../src/panels/properties/fields";
import { plainResetFailure, resetFailure } from "../../src/state-overrides";
import "../../src/state-target";
import { resetStore, status } from "../../src/store";

const files = vi.hoisted(() => ({}) as Record<string, unknown>);

vi.mock("../../src/ops", () => {
  const find = (node: Record<string, any>, id: string): Record<string, any> | null => {
    if (node.id === id) return node;
    for (const child of node.children ?? []) {
      const found = find(child, id);
      if (found) return found;
    }
    return null;
  };
  const view = () => ({
    file: (path: string) => files[path] ?? null,
    node: (screen: string, id: string) => {
      const file = files[`screens/${screen}.json`] as Record<string, any> | undefined;
      return file ? find(file.root, id) : null;
    },
  });
  return { send: vi.fn(), sendPlan: vi.fn(), view, preview: vi.fn(), cancelPreview: vi.fn() };
});

const wait = (ms = 0) => new Promise((resolve) => setTimeout(resolve, ms));

let host: HTMLElement;
const find = (testid: string) => host.querySelector(`[data-testid="${testid}"]`) as HTMLElement | null;

function context(target: EditTarget): PanelContext {
  return {
    node: { id: target.node, type: "frame", box: [0, 0, 1, 1], size: { w: 1, h: 1 }, resolved: {}, tokens: {}, children: [] },
    raw: { id: target.node, type: "frame" },
    target,
    tokens: undefined,
    mode: "light",
    errors: {},
    setError: () => {},
    live: () => ({ id: target.node, type: "frame" }),
    sectionErrors: {},
    clearSection: () => {},
    touch: () => {},
    commit: vi.fn(async () => true),
    rows: new Set(),
  };
}

const state = (node: string): EditTarget => ({ screen: "login", node, state: "loading" });

function mount(target: EditTarget, ...children: unknown[]) {
  render(h(Panel.Provider, { value: context(target) }, ...(children as never[])), host);
}

describe("state fields", () => {
  beforeEach(() => {
    resetStore();
    for (const key of Object.keys(files)) delete files[key];
    files["screens/login.json"] = {
      id: "login",
      root: { id: "root", type: "frame", children: [{ id: "title", type: "text", role: "heading", opacity: 0.8, radius: 4 }] },
      states: { loading: { overrides: [{ target: "title", set: { opacity: 0.5, radius: [1, 4, 4, 4] } }] } },
    };
    host = document.createElement("div");
    document.body.appendChild(host);
  });

  afterEach(async () => {
    render(null, host);
    await wait(20);
    host.remove();
  });

  it("gets the field of a Reset from its prop and not from its test id", async () => {
    mount(state("title"), h(ResetButton, { label: "Reset x", testid: "reset-unrelated-name", field: "opacity", onClick: () => {} }));
    await wait();
    expect(find("reset-unrelated-name")).not.toBeNull();
    mount(state("title"), h(ResetButton, { label: "Reset x", testid: "reset-opacity", field: "role", onClick: () => {} }));
    await wait();
    expect(find("reset-opacity")).toBeNull();
  });

  it("still shows a Reset without a field and outside a state", async () => {
    mount(state("title"), h(ResetButton, { label: "Reset x", testid: "reset-opacity", onClick: () => {} }));
    await wait();
    expect(find("reset-opacity")).not.toBeNull();
    mount({ screen: "login", node: "title", state: null }, h(ResetButton, { label: "Reset x", testid: "reset-role", field: "role", onClick: () => {} }));
    await wait();
    expect(find("reset-role")).not.toBeNull();
  });

  it("marks an overridden part that cannot be reset alone and says to reset the whole value", async () => {
    files["screens/login.json"] = {
      id: "login",
      root: { id: "root", type: "frame", children: [{ id: "title", type: "text", effects: [{ type: "drop-shadow", blur: 4 }] }] },
      states: { loading: { overrides: [{ target: "title", set: { effects: [{ type: "drop-shadow", blur: 4 }, { type: "drop-shadow", blur: 9 }] } }] } },
    };
    mount(state("title"), h(Row, { label: "Blur", field: "effects.1.blur", reset: () => {}, children: h("span", {}, "x") }));
    await wait();
    const mark = find("overridden-effects.1.blur");
    expect(mark?.getAttribute("aria-label")).toBe("Overridden in this state");
    expect(mark?.getAttribute("title")).toContain("Reset the whole effects");
    expect(find("reset-effects.1.blur")).toBeNull();
  });

  it("offers a Reset for the whole effects the state overrides, and only then", async () => {
    const effects = [{ type: "drop-shadow", blur: 4 }, { type: "drop-shadow", blur: 9 }];
    files["screens/login.json"] = {
      id: "login",
      root: { id: "root", type: "frame", children: [{ id: "title", type: "frame", effects: [effects[0]] }] },
      states: { loading: { overrides: [{ target: "title", set: { effects } }] } },
    };
    const ctx = { ...context(state("title")), raw: { id: "title", type: "frame", effects } };
    render(h(Panel.Provider, { value: ctx }, h(EffectsSection, {})), host);
    await wait();
    const button = find("reset-effects");
    expect(button).not.toBeNull();
    expect(button?.getAttribute("aria-label")).toBe("Reset effects");
    button?.click();
    await wait();
    expect(ctx.commit).toHaveBeenCalledTimes(1);
    expect((ctx.commit as any).mock.calls[0][0]).toBe("effects");
    expect((ctx.commit as any).mock.calls[0][1]).toEqual(unsetOf("effects"));
  });

  it("does not offer a whole effects Reset when the state does not override them", async () => {
    files["screens/login.json"] = {
      id: "login",
      root: { id: "root", type: "frame", children: [{ id: "title", type: "frame", effects: [{ type: "drop-shadow", blur: 4 }] }] },
      states: { loading: { overrides: [] } },
    };
    const ctx = { ...context(state("title")), raw: { id: "title", type: "frame", effects: [{ type: "drop-shadow", blur: 4 }] } };
    render(h(Panel.Provider, { value: ctx }, h(EffectsSection, {})), host);
    await wait();
    expect(find("reset-effects")).toBeNull();
    const base = { ...context({ screen: "login", node: "title", state: null }), raw: { id: "title", type: "frame", effects: [{ type: "drop-shadow", blur: 4 }] } };
    render(h(Panel.Provider, { value: base }, h(EffectsSection, {})), host);
    await wait();
    expect(find("reset-effects")).toBeNull();
  });

  it("labels the whole fill Reset for what it does", async () => {
    files["screens/login.json"] = {
      id: "login",
      root: { id: "root", type: "frame", children: [{ id: "title", type: "frame", fill: "#FFFFFF" }] },
      states: { loading: { overrides: [{ target: "title", set: { fill: { type: "radial", stops: [{ at: 0, color: "#FF0000" }, { at: 1, color: "#0000FF" }] } } }] } },
    };
    const raw = { id: "title", type: "frame", fill: { type: "radial", stops: [{ at: 0, color: "#FF0000" }, { at: 1, color: "#0000FF" }] } };
    render(h(Panel.Provider, { value: { ...context(state("title")), raw } }, h(FillSection, {})), host);
    await wait();
    expect(find("reset-fill.kind")?.getAttribute("aria-label")).toBe("Reset fill");
  });

  it("puts the select back on what the node has when a pick writes nothing", async () => {
    mount(
      state("title"),
      h(SelectField, {
        field: "role",
        label: "Role",
        value: "heading",
        options: [["", "None"], ["heading", "Heading"]],
        pick: (value: string): FieldChange[] => (value === "" ? unsetOf("role") : [{ kind: "set", field: "role", value }]),
      }),
    );
    await wait();
    const select = find("select-role") as HTMLSelectElement;
    select.value = "";
    select.dispatchEvent(new Event("change", { bubbles: true }));
    await wait();
    expect(select.value).toBe("heading");
  });
});

describe("plain Reset failure", () => {
  const error = { message: 'invalid value for "fill": invalid paint object (missing field `color`)', hint: "raw hint", path: null };

  it("replaces a raw server sentence for a Reset in a state", () => {
    const plain = plainResetFailure(state("title"), unsetOf("fill.stops.0.color"), error);
    expect(plain.message).toContain("could not be reset");
    expect(plain.message).toContain("@loading");
    expect(plain.message).not.toContain("invalid paint");
    expect(plain.hint).toBeNull();
  });

  it("keeps the error for an edit, outside a state, and for a planned change", () => {
    expect(plainResetFailure(state("title"), [{ kind: "set", field: "opacity", value: 1 }], error)).toBe(error);
    expect(plainResetFailure({ screen: "login", node: "title", state: null }, unsetOf("opacity"), error)).toBe(error);
    expect(plainResetFailure(state("title"), (() => []) as never, error)).toBe(error);
  });

  it("covers a side, a corner and a list element Reset, which are function specs", () => {
    const node = { id: "title", type: "frame", layout: { padding: [8, 8, 8, 8] }, radius: [4, 4, 4, 4], effects: [{ type: "drop-shadow", blur: 4 }] };
    for (const spec of [setSide("layout.padding", 1, 8, "reset"), setSide("radius", 2, 4, "reset"), resetElementKey("effects", 0, "blur")]) {
      const plain = plainResetFailure(state("title"), spec, error, node);
      expect(plain.message).toBe("This field could not be reset in @loading. Nothing was changed.");
      expect(plain.hint).toBeNull();
    }
  });

  it("keeps the error for a function spec that is an edit", () => {
    const node = { id: "title", type: "frame", layout: { padding: [8, 8, 8, 8] } };
    expect(plainResetFailure(state("title"), setSide("layout.padding", 1, 9), error, node)).toBe(error);
  });

  it("shows the plain sentence in the status line as well", () => {
    resetStore();
    const node = { id: "title", type: "frame", radius: [4, 4, 4, 4] };
    const shown = resetFailure(state("title"), setSide("radius", 2, 4, "reset"), error, node);
    expect(shown.message).toContain("could not be reset");
    expect(status.value.level).toBe("error");
    expect(status.value.message).toBe(shown.message);
  });

  it("leaves the status line alone for a failure that is not a Reset", () => {
    resetStore();
    const shown = resetFailure(state("title"), [{ kind: "set", field: "opacity", value: 1 }], error, null);
    expect(shown).toBe(error);
    expect(status.value.message).toBeUndefined();
  });

  it("treats a set with the reset verb as a Reset", () => {
    const plain = plainResetFailure(state("title"), [{ kind: "set", field: "radius.1", value: 0, verb: "reset" }], error);
    expect(plain.message).toContain("could not be reset");
  });
});
