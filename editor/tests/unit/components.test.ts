import { h, render } from "preact";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Plan, SendResult, View } from "../../src/ops";
import { send, sendPlan, view } from "../../src/ops";
import { CHANGED_BY_ANOTHER } from "../../src/refusal";
import type { Renderer } from "../../src/renderer";
import { rendererRev } from "../../src/session";
import { notify, project, resetStore, select, status, statusHold, view as viewSignal, viewDir } from "../../src/store";
import { ComponentHeader, ComponentInspector, ComponentSchema } from "../../src/panels/ComponentInspector";
import { cutNotice, labelMetrics, labelStyle, componentLayoutState, variantLabels, VariantCells, type ComponentLayout } from "../../src/panels/ComponentCanvas";
import { describeReference } from "../../src/panels/references";
import type { LayoutNode } from "../../src/panels/geometry";
import { Components } from "../../src/panels/Components";
import {
  baseIdOf,
  componentFocus,
  componentIds,
  focusNode,
  parseValues,
  planAddProp,
  planAddVariant,
  planNewComponent,
  planNewFromSelection,
  planRemoveProp,
  planRemoveVariant,
  previewKey,
  removeComponentBatch,
  slugOf,
} from "../../src/panels/components-model";

vi.mock("../../src/ops", async () => (await import("./ops-mock")).opsMock());

const button = {
  schema: "protodactyl/1",
  id: "button",
  props: { label: { type: "text", default: "Button" }, loud: { type: "boolean", default: false } } as Record<string, { type: string; default: unknown }>,
  variants: { kind: ["primary", "secondary"], size: ["s", "l"] } as Record<string, string[]>,
  base: { id: "button", type: "frame", children: [{ id: "label", type: "text", text: "{props.label}" }] },
  variantRules: [{ when: { kind: "secondary" }, target: "button", set: { opacity: 0.5 } }],
};

const login = {
  schema: "protodactyl/1",
  id: "login",
  root: {
    id: "root",
    type: "frame",
    children: [
      { id: "title", type: "text", text: "Hi" },
      {
        id: "submit",
        type: "frame",
        name: "Primary Action",
        fill: "{color.primary}",
        children: [{ id: "submit-label", type: "text", text: "Go" }],
      },
    ],
  },
};

function files(): Record<string, unknown> {
  return { "components/button.json": structuredClone(button), "screens/login.json": structuredClone(login) };
}

function viewOf(data: Record<string, unknown>): View {
  return { file: (path) => data[path] ?? null, node: () => null };
}

describe("component ids and names", () => {
  it("lists component ids from the project files, sorted", () => {
    expect(componentIds({ "components/b.json": {}, "screens/a.json": {}, "components/a.json": {}, "tokens.json": {} })).toEqual(["a", "b"]);
  });

  it("makes a kebab id from a name", () => {
    expect(slugOf("Primary Action")).toBe("primary-action");
    expect(slugOf("  --Hello, World!-- ")).toBe("hello-world");
    expect(slugOf("***")).toBe("");
  });

  it("reads a typed list of variant values", () => {
    expect(parseValues("primary, secondary , ghost")).toEqual(["primary", "secondary", "ghost"]);
    expect(parseValues("false, true")).toEqual([false, true]);
    expect(parseValues("1, 2.5, x")).toEqual([1, 2.5, "x"]);
    expect(parseValues(" , ")).toEqual([]);
  });

  it("maps a grid node id to its cell and base node id", () => {
    expect(baseIdOf("v3.label", "button")).toEqual({ cell: 3, node: "label" });
    expect(baseIdOf("v0", "button")).toEqual({ cell: 0, node: "button" });
    expect(baseIdOf("v12.a.b", "button")).toEqual({ cell: 12, node: "a.b" });
    expect(baseIdOf("root", "button")).toBeNull();
    expect(baseIdOf("other", "button")).toBeNull();
  });
});

describe("component plans", () => {
  it("adds an empty component with a unique id from the view", () => {
    const outcome = planNewComponent()(viewOf({}));
    expect(outcome).toEqual({
      batch: [
        {
          op: "component.add",
          component: { schema: "protodactyl/1", id: "new-component", base: { id: "new-component", type: "frame", size: { w: 160, h: 48 } } },
        },
      ],
      label: "add component new-component",
    });
    const taken = planNewComponent()(viewOf({ "components/new-component.json": {}, "components/new-component-2.json": {} }));
    expect("batch" in taken && (taken.batch[0].component as { id: string }).id).toBe("new-component-3");
  });

  it("makes a component from a node, which becomes an instance with the same id at the same index", () => {
    const outcome = planNewFromSelection("login", "submit")(viewOf(files()));
    expect(outcome).toEqual({
      batch: [
        {
          op: "component.add",
          component: {
            schema: "protodactyl/1",
            id: "primary-action",
            base: {
              id: "primary-action",
              type: "frame",
              name: "Primary Action",
              fill: "{color.primary}",
              children: [{ id: "submit-label", type: "text", text: "Go" }],
            },
          },
        },
        { op: "node.rm", screen: "login", id: "submit" },
        { op: "node.add", screen: "login", parent: "root", index: 1, node: { id: "submit", type: "instance", component: "primary-action" } },
      ],
      label: "make component primary-action from submit",
    });
  });

  it("takes the component id from the node id when it has no name, and makes it unique", () => {
    const data = files();
    const outcome = planNewFromSelection("login", "title")(viewOf(data));
    expect("batch" in outcome && (outcome.batch[0].component as { id: string }).id).toBe("title");
    data["components/title.json"] = {};
    const next = planNewFromSelection("login", "title")(viewOf(data));
    expect("batch" in next && (next.batch[0].component as { id: string }).id).toBe("title-2");
  });

  it("refuses when the node is gone, is the screen root, or changed after the person chose it", () => {
    expect(planNewFromSelection("login", "nope")(viewOf(files()))).toEqual({ refused: CHANGED_BY_ANOTHER, label: "make component from nope" });
    expect(planNewFromSelection("nope", "title")(viewOf(files()))).toEqual({ refused: CHANGED_BY_ANOTHER, label: "make component from title" });
    expect(planNewFromSelection("login", "root")(viewOf(files()))).toEqual({
      refused: "The screen's root cannot become a component.",
      label: "make component from root",
    });
    const plan = planNewFromSelection("login", "title");
    expect("batch" in plan(viewOf(files()))).toBe(true);
    const changed = files();
    (changed["screens/login.json"] as typeof login).root.children[0] = { id: "title", type: "text", text: "Changed" };
    expect(plan(viewOf(changed))).toEqual({ refused: CHANGED_BY_ANOTHER, label: "make component title from title" });
  });

  it("adds a variant by its own key and refuses a name that exists", () => {
    expect(planAddVariant("button", "state", ["idle", "busy"])(viewOf(files()))).toEqual({
      batch: [{ op: "component.set", id: "button", set: { "variants.state": ["idle", "busy"] } }],
      label: "add variant state to button",
    });
    expect(planAddVariant("button", "kind", ["a"])(viewOf(files()))).toEqual({
      refused: "A variant named kind already exists.",
      label: "add variant kind to button",
    });
    const plan = planAddVariant("button", "state", ["idle"]);
    expect("batch" in plan(viewOf(files()))).toBe(true);
    const later = files();
    (later["components/button.json"] as typeof button).variants.state = ["x"];
    expect(plan(viewOf(later))).toEqual({ refused: CHANGED_BY_ANOTHER, label: "add variant state to button" });
  });

  it("removes a variant by writing the variants of the view without it", () => {
    expect(planRemoveVariant("button", "size")(viewOf(files()))).toEqual({
      batch: [{ op: "component.set", id: "button", set: { variants: { kind: ["primary", "secondary"] } } }],
      label: "remove variant size from button",
    });
    const added = files();
    (added["components/button.json"] as typeof button).variants = { ...button.variants, extra: ["x"] } as typeof button.variants;
    const outcome = planRemoveVariant("button", "size")(viewOf(added));
    expect("batch" in outcome && outcome.batch[0].set).toEqual({ variants: { kind: ["primary", "secondary"], extra: ["x"] } });
  });

  it("refuses to remove a variant that is gone or whose values changed", () => {
    const gone = files();
    delete (gone["components/button.json"] as typeof button).variants.size;
    expect(planRemoveVariant("button", "size")(viewOf(gone))).toEqual({ refused: CHANGED_BY_ANOTHER, label: "remove variant size from button" });
    expect(planRemoveVariant("nope", "size")(viewOf(files()))).toEqual({ refused: CHANGED_BY_ANOTHER, label: "remove variant size from nope" });
    const plan = planRemoveVariant("button", "size");
    expect("batch" in plan(viewOf(files()))).toBe(true);
    const changed = files();
    (changed["components/button.json"] as typeof button).variants.size = ["s", "m", "l"];
    expect(plan(viewOf(changed))).toEqual({ refused: CHANGED_BY_ANOTHER, label: "remove variant size from button" });
  });

  it("adds and removes props the same way", () => {
    expect(planAddProp("button", "icon", "icon", null)(viewOf(files()))).toEqual({
      batch: [{ op: "component.set", id: "button", set: { "props.icon": { type: "icon", default: null } } }],
      label: "add prop icon to button",
    });
    expect(planAddProp("button", "label", "text", "x")(viewOf(files()))).toEqual({
      refused: "A prop named label already exists.",
      label: "add prop label to button",
    });
    expect(planRemoveProp("button", "loud")(viewOf(files()))).toEqual({
      batch: [{ op: "component.set", id: "button", set: { props: { label: { type: "text", default: "Button" } } } }],
      label: "remove prop loud from button",
    });
    const gone = files();
    delete (gone["components/button.json"] as typeof button).props.loud;
    expect(planRemoveProp("button", "loud")(viewOf(gone))).toEqual({ refused: CHANGED_BY_ANOTHER, label: "remove prop loud from button" });
  });

  it("removes a component with one delta", () => {
    expect(removeComponentBatch("button")).toEqual({ batch: [{ op: "component.rm", id: "button" }], label: "remove component button" });
  });
});

describe("the components panel", () => {
  let host: HTMLElement;
  let data: Record<string, unknown>;
  const wait = (ms = 0) => new Promise((resolve) => setTimeout(resolve, ms));
  const find = (testid: string) => host.querySelector(`[data-testid="${testid}"]`) as HTMLElement | null;
  const get = (testid: string) => {
    const found = find(testid);
    if (!found) throw new Error(`no ${testid}`);
    return found;
  };
  async function click(testid: string) {
    get(testid).click();
    await wait();
  }
  const ok = (changed: string[] = []): SendResult => ({ ok: true, projectRev: "p", changed, fileRevs: {}, entry: null });
  const calls = () => vi.mocked(send).mock.calls as unknown as [Record<string, unknown>[], string][];

  function fakeRenderer(): { renderer: Renderer; requests: unknown[] } {
    const requests: unknown[] = [];
    const renderer = {
      renderComponent: (request: unknown) => {
        requests.push(request);
        return { width: 4, height: 2, rgba: new Uint8ClampedArray(32) };
      },
    } as unknown as Renderer;
    return { renderer, requests };
  }

  beforeEach(() => {
    resetStore();
    data = files();
    project.value = { files: data, tokens: { $modes: ["light", "dark"] }, components: { button } } as never;
    host = document.createElement("div");
    document.body.appendChild(host);
    vi.mocked(send).mockReset();
    vi.mocked(send).mockResolvedValue(ok());
    vi.mocked(view).mockImplementation(() => viewOf(data));
    vi.mocked(sendPlan).mockReset();
    vi.mocked(sendPlan).mockImplementation(async (plan: Plan): Promise<SendResult> => {
      const outcome = plan(viewOf(data));
      if ("refused" in outcome) return { ok: false, conflict: true, currentRev: null, message: outcome.refused };
      return (send as unknown as (batch: unknown, label: string) => Promise<SendResult>)(outcome.batch, outcome.label);
    });
    rendererRev.value = "r1";
  });

  afterEach(async () => {
    render(null, host);
    await wait(10);
    host.remove();
  });

  it("lists each component with a preview of its default variant", () => {
    const { renderer, requests } = fakeRenderer();
    render(h(Components, { renderer }), host);
    expect(get("component-card-button").textContent).toContain("button");
    expect(get("component-card-button").textContent).toContain("2 variants");
    expect(find("component-preview-button")).not.toBeNull();
    expect(requests[0]).toMatchObject({ id: "button", all: false, mode: "light" });
  });

  it("opens a component in component view when it is chosen", async () => {
    render(h(Components, { renderer: fakeRenderer().renderer }), host);
    await click("component-card-button");
    expect(viewSignal.value).toBe("component");
    expect(viewDir.value).toBe("button");
  });

  it("creates an empty component and opens it", async () => {
    vi.mocked(send).mockResolvedValue(ok(["components/new-component.json"]));
    render(h(Components, { renderer: fakeRenderer().renderer }), host);
    await click("component-new");
    expect(calls()[0][1]).toBe("add component new-component");
    expect(calls()[0][0][0]).toMatchObject({ op: "component.add" });
    expect(viewSignal.value).toBe("component");
    expect(viewDir.value).toBe("new-component");
  });

  it("cannot make a component from the selection until a node is selected", async () => {
    render(h(Components, { renderer: fakeRenderer().renderer }), host);
    expect((get("component-new-from-selection") as HTMLButtonElement).disabled).toBe(true);
    select({ screen: "login", node: "submit" });
    await wait();
    expect((get("component-new-from-selection") as HTMLButtonElement).disabled).toBe(false);
  });

  it("makes a component from the selected node in one batch and opens it", async () => {
    vi.mocked(send).mockResolvedValue(ok(["components/primary-action.json", "screens/login.json"]));
    select({ screen: "login", node: "submit" });
    render(h(Components, { renderer: fakeRenderer().renderer }), host);
    await click("component-new-from-selection");
    expect(calls()).toHaveLength(1);
    expect(calls()[0][0].map((op) => op.op)).toEqual(["component.add", "node.rm", "node.add"]);
    expect(viewDir.value).toBe("primary-action");
  });

  it("shows the server's refusal where the person clicked and does nothing else", async () => {
    vi.mocked(send).mockResolvedValue({
      ok: false,
      conflict: false,
      message: 'node "submit" is still referenced',
      code: "REFERENCED",
      hint: 're-run with --cascade (or set "cascade": true in apply)',
      details: { references: ["flows.json links[0].from"] },
    });
    select({ screen: "login", node: "submit" });
    render(h(Components, { renderer: fakeRenderer().renderer }), host);
    await click("component-new-from-selection");
    expect(calls()).toHaveLength(1);
    const alert = get("components-alert");
    expect(alert.getAttribute("role")).toBe("alert");
    expect(alert.textContent).toContain('The node "submit" is still used');
    expect(alert.textContent).not.toContain("--");
    expect(alert.textContent).not.toContain("cascade");
    expect([...alert.querySelectorAll("li .ref-words")].map((item) => item.textContent)).toEqual(["Flow link 1 starts at this node"]);
    expect([...alert.querySelectorAll("li .ref-file")].map((item) => item.textContent)).toEqual(["flows.json links[0].from"]);
    expect(alert.textContent).not.toContain("Remove or change what uses it first");
    expect(alert.textContent).toContain("Open the place listed");
    expect(viewSignal.value).toBe("screen");
  });

  it("clears the alert when the selection changes", async () => {
    vi.mocked(send).mockResolvedValue({ ok: false, conflict: false, message: "bad", code: "REFERENCED", hint: null, details: null });
    select({ screen: "login", node: "submit" });
    render(h(Components, { renderer: fakeRenderer().renderer }), host);
    await click("component-new-from-selection");
    expect(find("components-alert")).not.toBeNull();
    select({ node: "title" });
    await wait();
    expect(find("components-alert")).toBeNull();
  });
});

describe("the component's own panel", () => {
  let host: HTMLElement;
  let data: Record<string, unknown>;
  const wait = (ms = 0) => new Promise((resolve) => setTimeout(resolve, ms));
  const find = (testid: string) => host.querySelector(`[data-testid="${testid}"]`) as HTMLElement | null;
  const get = (testid: string) => {
    const found = find(testid);
    if (!found) throw new Error(`no ${testid}`);
    return found;
  };
  async function click(testid: string) {
    get(testid).click();
    await wait();
  }
  async function typeInto(testid: string, value: string) {
    const input = get(testid) as HTMLInputElement;
    input.focus();
    input.value = value;
    input.dispatchEvent(new Event("input", { bubbles: true }));
    await wait();
  }
  const calls = () => vi.mocked(send).mock.calls as unknown as [Record<string, unknown>[], string][];

  beforeEach(() => {
    resetStore();
    data = files();
    host = document.createElement("div");
    document.body.appendChild(host);
    vi.mocked(send).mockReset();
    vi.mocked(send).mockResolvedValue({ ok: true, projectRev: "p", changed: [], fileRevs: {}, entry: null });
    vi.mocked(view).mockImplementation(() => viewOf(data));
    vi.mocked(sendPlan).mockReset();
    vi.mocked(sendPlan).mockImplementation(async (plan: Plan): Promise<SendResult> => {
      const outcome = plan(viewOf(data));
      if ("refused" in outcome) return { ok: false, conflict: true, currentRev: null, message: outcome.refused };
      return (send as unknown as (batch: unknown, label: string) => Promise<SendResult>)(outcome.batch, outcome.label);
    });
    rendererRev.value = "r1";
  });

  afterEach(async () => {
    render(null, host);
    await wait(10);
    host.remove();
  });

  it("lists the variants and props of the component", () => {
    render(h(ComponentSchema, { id: "button" }), host);
    expect(get("variant-row-kind").textContent).toContain("primary, secondary");
    expect(get("variant-row-size").textContent).toContain("s, l");
    expect(get("prop-row-label").textContent).toContain("text");
    expect(get("prop-row-loud").textContent).toContain("boolean");
  });

  it("adds a variant with its values", async () => {
    render(h(ComponentSchema, { id: "button" }), host);
    await typeInto("variant-add-name", "state");
    await typeInto("variant-add-values", "idle, busy");
    await click("variant-add-submit");
    expect(calls()).toEqual([[[{ op: "component.set", id: "button", set: { "variants.state": ["idle", "busy"] } }], "add variant state to button"]]);
  });

  it("removes a variant", async () => {
    render(h(ComponentSchema, { id: "button" }), host);
    await click("variant-remove-size");
    expect(calls()[0][1]).toBe("remove variant size from button");
  });

  it("adds a prop with its type and default", async () => {
    render(h(ComponentSchema, { id: "button" }), host);
    await typeInto("prop-add-name", "count");
    const type = get("prop-add-type") as HTMLSelectElement;
    type.value = "number";
    type.dispatchEvent(new Event("change", { bubbles: true }));
    await typeInto("prop-add-default", "3");
    await click("prop-add-submit");
    expect(calls()).toEqual([[[{ op: "component.set", id: "button", set: { "props.count": { type: "number", default: 3 } } }], "add prop count to button"]]);
  });

  it("removes a prop", async () => {
    render(h(ComponentSchema, { id: "button" }), host);
    await click("prop-remove-loud");
    expect(calls()[0][1]).toBe("remove prop loud from button");
  });

  it("says a variant exists when the name is taken, at the form", async () => {
    render(h(ComponentSchema, { id: "button" }), host);
    await typeInto("variant-add-name", "kind");
    await typeInto("variant-add-values", "a");
    await click("variant-add-submit");
    expect(calls()).toHaveLength(0);
    expect(get("variant-alert").textContent).toContain("A variant named kind already exists.");
    expect(get("variant-alert").getAttribute("role")).toBe("alert");
    await typeInto("variant-add-name", "kinds");
    expect(find("variant-alert")).toBeNull();
  });

  it("shows the server's refusal when a variant is still used", async () => {
    vi.mocked(send).mockResolvedValue({ ok: false, conflict: false, message: "a rule uses variant size", code: "INVALID_VALUE", hint: "remove the rule first", details: null });
    render(h(ComponentSchema, { id: "button" }), host);
    await click("variant-remove-size");
    expect(get("variant-alert").textContent).toContain("a rule uses variant size");
    expect(get("variant-alert").textContent).toContain("remove the rule first");
  });

  it("removes the component and shows the references when it is used", async () => {
    vi.mocked(send).mockResolvedValue({
      ok: false,
      conflict: false,
      message: 'component "button" is still referenced',
      code: "REFERENCED",
      hint: "use component.put to change it in place; instances keep working when their variants and props still exist",
      details: { references: ["screens/login.json submit.component"] },
    });
    render(h(ComponentHeader, { id: "button" }), host);
    await click("component-remove");
    expect(calls()).toEqual([[[{ op: "component.rm", id: "button" }], "remove component button"]]);
    const alert = get("component-alert");
    expect(alert.textContent).toContain('The component "button" is still used');
    expect(alert.textContent).not.toContain("component.put");
    expect([...alert.querySelectorAll("li .ref-words")].map((item) => item.textContent)).toEqual(['Screen login: node "submit" shows this component']);
  });

  it("leaves the component view when the component was removed", async () => {
    viewSignal.value = "component";
    viewDir.value = "button";
    render(h(ComponentHeader, { id: "button" }), host);
    await click("component-remove");
    expect(viewSignal.value).toBe("screen");
    expect(viewDir.value).toBeNull();
  });
});

function layoutOf(ids: string[]): ComponentLayout {
  const node = (id: string, children: LayoutNode[] = []): LayoutNode => ({
    id,
    type: "frame",
    box: [0, 0, 10, 10],
    size: { w: 10, h: 10 },
    resolved: {},
    tokens: {},
    children,
  });
  return {
    component: "button",
    variants: [{}],
    total: 1,
    layout: {
      screen: "component-preview",
      state: null,
      mode: "light",
      device: "phone",
      width: 100,
      height: 100,
      root: node("root", [node("v0", ids.map((id) => node(`v0.${id}`)))]),
    },
  };
}

describe("the component inspector keeps the person's place", () => {
  let host: HTMLElement;
  let data: Record<string, unknown>;
  let gate: Promise<void> | null = null;
  const wait = (ms = 0) => new Promise((resolve) => setTimeout(resolve, ms));
  const find = (testid: string) => host.querySelector(`[data-testid="${testid}"]`) as HTMLElement | null;
  const get = (testid: string) => {
    const found = find(testid);
    if (!found) throw new Error(`no ${testid}`);
    return found;
  };
  const calls = () => vi.mocked(send).mock.calls as unknown as [Record<string, unknown>[], string][];
  const withoutChildren = () => ({ ...structuredClone(button), base: { ...button.base, children: [] } });

  beforeEach(() => {
    resetStore();
    gate = null;
    data = files();
    project.value = { files: data, tokens: { $modes: ["light", "dark"] }, components: { button } } as never;
    viewSignal.value = "component";
    viewDir.value = "button";
    focusNode("button", "label", 0);
    componentLayoutState.value = layoutOf(["label"]);
    host = document.createElement("div");
    document.body.appendChild(host);
    vi.mocked(send).mockReset();
    vi.mocked(send).mockResolvedValue({ ok: true, projectRev: "p", changed: [], fileRevs: {}, entry: null });
    vi.mocked(view).mockImplementation(() => viewOf(data));
    vi.mocked(sendPlan).mockReset();
    vi.mocked(sendPlan).mockImplementation(async (plan: Plan): Promise<SendResult> => {
      if (gate) await gate;
      const outcome = plan(viewOf(data));
      if ("refused" in outcome) return { ok: false, conflict: true, currentRev: null, message: outcome.refused };
      return (send as unknown as (batch: unknown, label: string) => Promise<SendResult>)(outcome.batch, outcome.label);
    });
    rendererRev.value = "r1";
  });

  afterEach(async () => {
    render(null, host);
    await wait(10);
    host.remove();
    componentLayoutState.value = null;
    componentFocus.value = { component: null, node: null, cell: 0 };
  });

  it("shows the ruled sentence in the panel when the node it was editing is gone", async () => {
    render(h(ComponentInspector, {}), host);
    expect(get("component-node-id").textContent).toBe("label");
    data["components/button.json"] = withoutChildren();
    rendererRev.value = "r2";
    await wait();
    expect(get("component-node-id").textContent).toBe("label");
    get("check-visible").click();
    await wait();
    expect(calls()).toHaveLength(0);
    expect(get("error-visible").textContent).toContain(CHANGED_BY_ANOTHER);
    expect(get("error-visible").getAttribute("role")).toBe("alert");
    expect(get("component-node-id").textContent).toBe("label");
  });

  it("shows the ruled sentence next to the notice when the component is gone", async () => {
    render(h(ComponentInspector, {}), host);
    let release = () => {};
    gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    get("check-visible").click();
    await wait();
    delete data["components/button.json"];
    rendererRev.value = "r2";
    await wait();
    release();
    await wait();
    expect(get("component-missing").textContent).toContain("Component button was not found.");
    expect(get("error-visible").textContent).toContain(CHANGED_BY_ANOTHER);
    expect(viewSignal.value).toBe("component");
  });

  it("returns to the screen with a reason when an undo removes the component nobody was editing", async () => {
    select({ screen: "login" });
    render(h(ComponentInspector, {}), host);
    delete data["components/button.json"];
    rendererRev.value = "r2";
    await wait();
    expect(viewSignal.value).toBe("screen");
    expect(viewDir.value).toBeNull();
    expect(status.value.message).toContain("button");
    expect(status.value.message).toContain("no longer exists");
  });

  it("keeps the reason readable when the undo's own message arrives after the redirect", async () => {
    select({ screen: "login" });
    render(h(ComponentInspector, {}), host);
    delete data["components/button.json"];
    rendererRev.value = "r2";
    await wait();
    notify("Undo: add component button", "info");
    await wait();
    expect(status.value.message).toContain("Undo: add component button");
    expect(status.value.message).toContain("Component button no longer exists, so the screen is shown.");
    await wait(1200);
    expect(status.value.message).toContain("no longer exists");
  });

  it("keeps the reason readable through a second message from the server's change notice", async () => {
    select({ screen: "login" });
    render(h(ComponentInspector, {}), host);
    delete data["components/button.json"];
    rendererRev.value = "r2";
    await wait();
    notify("Undo: add component button", "info");
    await wait();
    notify("Undo: add component button", "info");
    await wait();
    expect(status.value.message).toContain("Component button no longer exists, so the screen is shown.");
  });

  it("keeps a warning a warning when it adds the reason to it", async () => {
    select({ screen: "login" });
    render(h(ComponentInspector, {}), host);
    delete data["components/button.json"];
    rendererRev.value = "r2";
    await wait();
    notify("A font is missing", "warn");
    await wait();
    expect(status.value.message).toContain("no longer exists");
    expect(status.value.level).toBe("warn");
  });

  it("keeps the reason beside a held error when the server's change notice follows", async () => {
    select({ screen: "login" });
    notify("couldn't apply the edit", "error");
    render(h(ComponentInspector, {}), host);
    delete data["components/button.json"];
    rendererRev.value = "r2";
    await wait();
    expect(status.value.message).toBe("couldn't apply the edit");
    expect(statusHold.value.later?.message).toContain("no longer exists");
    notify("agent edited components/button.json", "info");
    await wait();
    expect(status.value.message).toBe("couldn't apply the edit");
    expect(statusHold.value.later?.message).toContain("agent edited components/button.json");
    expect(statusHold.value.later?.message).toContain("Component button no longer exists, so the screen is shown.");
  });

  it("keeps an undo message that waited behind a held error when it adds the reason", async () => {
    select({ screen: "login" });
    notify("couldn't apply the edit", "error");
    notify("Undo: add component button", "info");
    render(h(ComponentInspector, {}), host);
    delete data["components/button.json"];
    rendererRev.value = "r2";
    await wait();
    expect(status.value.message).toBe("couldn't apply the edit");
    expect(statusHold.value.later?.message).toContain("Undo: add component button");
    expect(statusHold.value.later?.message).toContain("Component button no longer exists, so the screen is shown.");
  });

  it("keeps the reason readable when the undo's own message was there before the redirect", async () => {
    select({ screen: "login" });
    notify("Undo: add component button", "info");
    render(h(ComponentInspector, {}), host);
    delete data["components/button.json"];
    rendererRev.value = "r2";
    await wait();
    expect(status.value.message).toContain("Undo: add component button");
    expect(status.value.message).toContain("no longer exists");
  });

  it("ends on the screen when the person acted within the window, as soon as the window ends", async () => {
    select({ screen: "login" });
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "Date"] });
    try {
      render(h(ComponentInspector, {}), host);
      await vi.advanceTimersByTimeAsync(10);
      get("check-visible").click();
      await vi.advanceTimersByTimeAsync(10);
      delete data["components/button.json"];
      rendererRev.value = "r2";
      await vi.advanceTimersByTimeAsync(10);
      expect(viewSignal.value).toBe("component");
      expect(find("component-missing")).not.toBeNull();
      await vi.advanceTimersByTimeAsync(3000);
      expect(viewSignal.value).toBe("component");
      await vi.advanceTimersByTimeAsync(1500);
      expect(viewSignal.value).toBe("screen");
      expect(viewDir.value).toBeNull();
      notify("Undo: add component button", "info");
      await vi.advanceTimersByTimeAsync(1000);
      expect(status.value.message).toContain("Component button no longer exists, so the screen is shown.");
    } finally {
      vi.useRealTimers();
    }
  });

  it("starts the window again when the person acts once more while the component is gone", async () => {
    select({ screen: "login" });
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "Date"] });
    try {
      render(h(ComponentInspector, {}), host);
      await vi.advanceTimersByTimeAsync(10);
      get("check-visible").click();
      await vi.advanceTimersByTimeAsync(10);
      delete data["components/button.json"];
      rendererRev.value = "r2";
      await vi.advanceTimersByTimeAsync(3000);
      get("check-visible").click();
      await vi.advanceTimersByTimeAsync(3000);
      expect(viewSignal.value).toBe("component");
      await vi.advanceTimersByTimeAsync(1500);
      expect(viewSignal.value).toBe("screen");
    } finally {
      vi.useRealTimers();
    }
  });

  it("drops the timer when the panel goes away", async () => {
    select({ screen: "login" });
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "Date"] });
    try {
      render(h(ComponentInspector, {}), host);
      await vi.advanceTimersByTimeAsync(10);
      get("check-visible").click();
      await vi.advanceTimersByTimeAsync(10);
      delete data["components/button.json"];
      rendererRev.value = "r2";
      await vi.advanceTimersByTimeAsync(10);
      render(null, host);
      viewSignal.value = "tokens";
      await vi.advanceTimersByTimeAsync(6000);
      expect(viewSignal.value).toBe("tokens");
    } finally {
      vi.useRealTimers();
    }
  });

  it("keeps Properties for a hidden node that has no box in the grid, and turns it back on", async () => {
    (data["components/button.json"] as typeof button).base.children[0] = { id: "label", type: "text", text: "x", visible: false } as never;
    componentLayoutState.value = layoutOf([]);
    render(h(ComponentInspector, {}), host);
    expect(find("properties")).not.toBeNull();
    expect(find("component-waiting")).toBeNull();
    expect((get("check-visible") as HTMLInputElement).checked).toBe(false);
    get("check-visible").click();
    await wait();
    expect(calls()).toHaveLength(1);
    expect(calls()[0][1]).toBe("change visibility of label");
  });

  it("keeps Properties for a node with empty text that has no box", async () => {
    (data["components/button.json"] as typeof button).base.children[0] = { id: "label", type: "text", text: "" } as never;
    componentLayoutState.value = layoutOf([]);
    render(h(ComponentInspector, {}), host);
    expect(find("properties")).not.toBeNull();
    expect(find("component-waiting")).toBeNull();
  });

  it("keeps Properties while the preview has not arrived", () => {
    componentLayoutState.value = null;
    render(h(ComponentInspector, {}), host);
    expect(find("properties")).not.toBeNull();
  });
});

describe("what the grid says about itself", () => {
  it("says so when the list of variants was cut", () => {
    expect(cutNotice(64, 75)).toBe("Showing 64 of 75 variants");
    expect(cutNotice(9, 9)).toBeNull();
    expect(cutNotice(1, 1)).toBeNull();
  });

  it("keeps a label above its cell, as wide as the cell and the gap beside it, one line per prop", () => {
    const metrics = { font: 8, line: 10, lines: 3 };
    expect(labelStyle([40, 100, 120, 50], metrics)).toEqual({ left: "40px", top: "70px", width: "144px", fontSize: "8px", lineHeight: "10px" });
    expect(labelStyle([40, 4, 120, 50], metrics)).toEqual({ left: "40px", top: "0px", width: "144px", fontSize: "8px", lineHeight: "10px" });
  });

  it("sizes the label text so the longest line fits the cell and all lines fit the gap above it", () => {
    const { parts } = variantLabels(NINE);
    const metrics = labelMetrics(parts, 95);
    expect(metrics.lines).toBe(3);
    expect(metrics.line * metrics.lines).toBeLessThanOrEqual(30);
    expect(metrics.font).toBeLessThan(metrics.line);
    const longest = Math.max(...parts.flatMap((entry) => entry.map((part) => part.length)));
    expect(longest * metrics.font * 0.62).toBeLessThanOrEqual(95 + 24);
    expect(labelMetrics([["kind=primary"]], 184).font).toBe(11);
  });
});

const NINE = [
  { disabled: false, kind: "primary", loading: false },
  { disabled: false, kind: "secondary", loading: false },
  { disabled: false, kind: "secondary", loading: true },
  { disabled: true, kind: "primary", loading: false },
  { disabled: true, kind: "primary", loading: true },
  { disabled: true, kind: "secondary", loading: false },
  { disabled: true, kind: "secondary", loading: true },
  { disabled: false, kind: "primary", loading: true },
  { disabled: false, kind: "ghost", loading: false },
];

describe("what a variant label says", () => {
  it("gives nine distinct labels for the nine button variants", () => {
    const { labels, constants } = variantLabels(NINE);
    expect(labels).toHaveLength(9);
    expect(new Set(labels).size).toBe(9);
    expect(constants).toBe("");
    expect(labels[1]).toBe("disabled=false, kind=secondary, loading=false");
  });

  it("leaves out a prop that has the same value in every cell and names it once", () => {
    const shown = NINE.filter((variant) => variant.disabled === false);
    const { labels, constants } = variantLabels(shown);
    expect(constants).toBe("disabled: false");
    expect(labels.every((label) => !label.includes("disabled"))).toBe(true);
    expect(new Set(labels).size).toBe(shown.length);
    expect(labels[0]).toBe("kind=primary, loading=false");
  });

  it("gives 64 distinct labels for a 64 cell grid", () => {
    const cells: Record<string, unknown>[] = [];
    for (const a of ["a0", "a1", "a2", "a3"]) for (const b of ["b0", "b1", "b2", "b3"]) for (const c of ["c0", "c1", "c2", "c3"]) cells.push({ a, b, c });
    const { labels } = variantLabels(cells);
    expect(labels).toHaveLength(64);
    expect(new Set(labels).size).toBe(64);
  });

  it("keeps the whole text for a single cell and says default when there are no props", () => {
    expect(variantLabels([{ kind: "primary", size: "m" }])).toEqual({ labels: ["kind=primary, size=m"], parts: [["kind=primary", "size=m"]], constants: "" });
    expect(variantLabels([{}])).toEqual({ labels: ["default"], parts: [["default"]], constants: "" });
  });
});

describe("the cells carry the full text for hover and keyboard", () => {
  let host: HTMLElement;
  beforeEach(() => {
    host = document.createElement("div");
    document.body.appendChild(host);
  });
  afterEach(() => {
    render(null, host);
    host.remove();
  });

  it("gives every cell its whole variant as title and accessible name, and makes it focusable", () => {
    const base = layoutOf([]);
    const cells = NINE.slice(0, 2);
    const layout: ComponentLayout = {
      ...base,
      variants: cells,
      total: 2,
      layout: { ...base.layout, root: { ...base.layout.root, children: [0, 1].map((index) => ({ ...base.layout.root.children[0], id: `v${index}`, box: [index * 200 + 32, 40, 184, 40] as [number, number, number, number], children: [] })) } },
    };
    render(h(VariantCells, { layout }), host);
    const cell = host.querySelector('[data-testid="variant-cell-1"]') as HTMLElement;
    expect(cell.getAttribute("title")).toBe("disabled=false, kind=secondary, loading=false");
    expect(cell.getAttribute("aria-label")).toBe("disabled=false, kind=secondary, loading=false");
    expect(cell.tabIndex).toBe(0);
    expect((host.querySelector('[data-testid="variant-label-1"]') as HTMLElement).textContent).toBe("kind=secondary");
    expect(host.querySelector('[data-testid="variant-label-1"]')!.getAttribute("title")).toBeNull();
  });
});

describe("a reference in words a person can act on", () => {
  it("names the screen and node, the state, the flow link and the annotation", () => {
    expect(describeReference("flows.json links[0].from")).toEqual({ text: "Flow link 1 starts at this node", file: "flows.json links[0].from" });
    expect(describeReference("flows.json links[2].to").text).toBe("Flow link 3 ends at this node");
    expect(describeReference("screens/login.json states.loading.overrides[0]").text).toBe('Screen login, state "loading": override 1');
    expect(describeReference("screens/login.json annotations[1]").text).toBe("Screen login: annotation 2");
    expect(describeReference("screens/login.json submit.component").text).toBe('Screen login: node "submit" shows this component');
    expect(describeReference("screens/login.json: submit.fill").text).toBe('Screen login: node "submit", fill');
    expect(describeReference("screens/login.json: submit.fill").file).toBe("screens/login.json submit.fill");
  });

  it("names variant rules and nodes inside components", () => {
    expect(describeReference("components/button.json variantRules[1]").text).toBe("Component button: variant rule 2");
    expect(describeReference("components/button.json label.fill").text).toBe('Component button: node "label", fill');
    expect(describeReference("components/card.json slot.component").text).toBe('Component card: node "slot" shows this component');
  });

  it("names the node a state inserted", () => {
    expect(describeReference("screens/login.json states.error.overrides[0] banner.fill").text).toBe('Screen login, state "error": override 1, node "banner", fill');
    expect(describeReference("screens/login.json states.error.overrides[1] retry.component").text).toBe(
      'Screen login, state "error": override 2, node "retry" shows this component',
    );
  });
});

describe("which component cards redraw", () => {
  const chip = { schema: "protodactyl/1", id: "chip", base: { id: "chip", type: "frame", children: [{ id: "b", type: "instance", component: "button" }] } };
  const other = { schema: "protodactyl/1", id: "other", base: { id: "other", type: "frame" } };
  const tokens = { $modes: ["light", "dark"], color: { primary: { $value: "#112233" } } };
  const at = (data: Record<string, unknown>) => ({ file: (path: string) => data[path] ?? null, node: () => null }) as View;
  const base = () => ({ "components/button.json": structuredClone(button), "components/chip.json": structuredClone(chip), "components/other.json": structuredClone(other), "tokens.json": structuredClone(tokens) });

  it("is the same when nothing the component uses changed", () => {
    const one = previewKey(at(base()), "other", "light");
    const changed = base();
    (changed["components/button.json"] as typeof button).variants.size = ["s"];
    expect(previewKey(at(changed), "other", "light")).toBe(one);
  });

  it("changes with the component's own file, a component it uses, the tokens and the mode", () => {
    const before = previewKey(at(base()), "chip", "light");
    const own = base();
    (own["components/chip.json"] as typeof chip).base.id = "chip2";
    expect(previewKey(at(own), "chip", "light")).not.toBe(before);
    const used = base();
    (used["components/button.json"] as typeof button).variants.size = ["s"];
    expect(previewKey(at(used), "chip", "light")).not.toBe(before);
    const token = base();
    (token["tokens.json"] as typeof tokens).color.primary.$value = "#000000";
    expect(previewKey(at(token), "chip", "light")).not.toBe(before);
    expect(previewKey(at(base()), "chip", "dark")).not.toBe(before);
  });
});

describe("the cards draw only what changed", () => {
  let host: HTMLElement;
  let data: Record<string, unknown>;
  const wait = (ms = 0) => new Promise((resolve) => setTimeout(resolve, ms));
  const counts: Record<string, number> = {};
  const renderer = {
    renderComponent: (request: { id: string }) => {
      counts[request.id] = (counts[request.id] ?? 0) + 1;
      return { width: 4, height: 2, rgba: new Uint8ClampedArray(32) };
    },
  } as unknown as Renderer;

  beforeEach(() => {
    resetStore();
    for (const key of Object.keys(counts)) delete counts[key];
    data = {
      ...files(),
      "components/other.json": { schema: "protodactyl/1", id: "other", base: { id: "other", type: "frame" } },
      "tokens.json": { $modes: ["light", "dark"] },
    };
    project.value = { files: data, tokens: { $modes: ["light", "dark"] }, components: { button } } as never;
    host = document.createElement("div");
    document.body.appendChild(host);
    vi.mocked(view).mockImplementation(() => viewOf(data));
    rendererRev.value = "r1";
  });

  afterEach(async () => {
    render(null, host);
    await wait(10);
    host.remove();
  });

  it("redraws one card when only its component changed, and all of them when the tokens change", async () => {
    render(h(Components, { renderer }), host);
    await wait();
    expect(counts).toEqual({ button: 1, other: 1 });
    data = { ...data, "components/button.json": { ...structuredClone(button), variants: { kind: ["primary"] } } };
    project.value = { ...(project.value as object), files: data } as never;
    rendererRev.value = "r2";
    await wait();
    expect(counts).toEqual({ button: 2, other: 1 });
    data = { ...data, "tokens.json": { $modes: ["light", "dark"], color: { primary: { $value: "#000000" } } } };
    project.value = { ...(project.value as object), files: data } as never;
    rendererRev.value = "r3";
    await wait();
    expect(counts).toEqual({ button: 3, other: 2 });
  });
});
