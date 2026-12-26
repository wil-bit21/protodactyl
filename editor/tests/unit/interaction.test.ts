import { h, render } from "preact";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Project } from "../../src/api";
import { send, sendPlan } from "../../src/ops";
import type { PlanOutcome } from "../../src/ops";
import { newLinkPlan } from "../../src/flow-links";
import { InteractionSection, buildLink, linkPlan, unlinkOps } from "../../src/panels/properties/interaction";
import { Panel, type PanelContext } from "../../src/panels/properties/context";
import { CHANGED_BY_ANOTHER } from "../../src/refusal";
import { project, resetStore } from "../../src/store";

const files = vi.hoisted(() => ({}) as Record<string, unknown>);

vi.mock("../../src/ops", () => {
  const view = () => ({ file: (path: string) => files[path] ?? null, node: () => null });
  const send = vi.fn();
  const sendPlan = vi.fn(async (plan: (view: unknown) => PlanOutcome) => {
    const outcome = plan(view());
    if ("refused" in outcome) return { ok: false, conflict: true, currentRev: null, message: outcome.refused };
    if (!outcome.batch.length) return { ok: true, projectRev: null, changed: [], fileRevs: {}, entry: null };
    return (send as unknown as (batch: unknown, label: string) => Promise<unknown>)(outcome.batch, outcome.label);
  });
  return { send, sendPlan, view, preview: vi.fn(), cancelPreview: vi.fn() };
});

const sendMock = send as unknown as ReturnType<typeof vi.fn>;
const wait = (ms = 0) => new Promise((resolve) => setTimeout(resolve, ms));

let host: HTMLElement;

const find = (testid: string) => host.querySelector(`[data-testid="${testid}"]`) as HTMLElement | null;
const control = <T extends HTMLElement = HTMLElement>(testid: string): T => {
  const found = find(testid);
  if (!found) throw new Error(`no ${testid}`);
  return found as T;
};
const choose = async (testid: string, value: string) => {
  const select = control<HTMLSelectElement>(testid);
  select.value = value;
  select.dispatchEvent(new Event("change", { bubbles: true }));
  await wait();
};
const typeInto = async (testid: string, value: string) => {
  const input = control<HTMLInputElement>(testid);
  input.value = value;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  await wait();
};
const press = async (testid: string) => {
  control(testid).click();
  await wait();
};
const sent = () => sendMock.mock.calls as [Record<string, unknown>[], string][];

function context(target: PanelContext["target"]): PanelContext {
  return {
    node: { id: target.node, type: "frame", box: [0, 0, 1, 1], size: { w: 1, h: 1 }, resolved: {}, tokens: {}, children: [] },
    raw: { id: target.node, type: "text" },
    target,
    tokens: undefined,
    mode: "light",
    errors: {},
    setError: () => {},
    live: () => ({ id: target.node, type: "text" }),
    sectionErrors: {},
    clearSection: () => {},
    touch: () => {},
    commit: async () => true,
    rows: new Set(),
  };
}

function mount(target: PanelContext["target"] = { screen: "login", node: "title", state: null }) {
  render(h(Panel.Provider, { value: context(target) }, h(InteractionSection, {})), host);
}

function flows(links: Record<string, unknown>[]) {
  files["flows.json"] = { schema: "protodactyl/1", start: "login", links };
}

describe("flow link ops", () => {
  const blank = { on: "tap", action: "navigate", to: "", url: "", state: "", position: "", transition: "", duration: "", delay: "" } as const;

  it("builds a navigate link with a transition", () => {
    expect(buildLink("login/title", { ...blank, to: "home", transition: "push", duration: "250" }, null)).toEqual({
      op: "flow.link",
      from: "login/title",
      on: "tap",
      action: "navigate",
      to: "home",
      transition: { type: "push", duration: 250 },
    });
  });

  it("defaults the transition duration", () => {
    const op = buildLink("login/title", { ...blank, to: "home", transition: "slide" }, null) as Record<string, any>;
    expect(op.transition).toEqual({ type: "slide", duration: 250 });
  });

  it("builds each action kind with only its own fields", () => {
    expect(buildLink("a/b", { ...blank, action: "overlay", to: "sheet", position: "bottom", url: "x", state: "y" }, null)).toEqual({
      op: "flow.link",
      from: "a/b",
      on: "tap",
      action: "overlay",
      to: "sheet",
      position: "bottom",
    });
    expect(buildLink("a/b", { ...blank, action: "open-url", url: "https://example.com", to: "home" }, null)).toEqual({
      op: "flow.link",
      from: "a/b",
      on: "tap",
      action: "open-url",
      url: "https://example.com",
    });
    expect(buildLink("a/b", { ...blank, action: "set-state", state: "loading", to: "home" }, null)).toEqual({
      op: "flow.link",
      from: "a/b",
      on: "tap",
      action: "set-state",
      state: "loading",
    });
    expect(buildLink("a/b", { ...blank, action: "back", to: "home" }, null)).toEqual({ op: "flow.link", from: "a/b", on: "tap", action: "back" });
    expect(buildLink("a/b", { ...blank, action: "close-overlay" }, null)).toEqual({ op: "flow.link", from: "a/b", on: "tap", action: "close-overlay" });
  });

  it("adds the delay for an after-delay trigger", () => {
    expect(buildLink("a/b", { ...blank, on: "after-delay", action: "navigate", to: "home", delay: "1500" }, null)).toEqual({
      op: "flow.link",
      from: "a/b",
      on: "after-delay",
      action: "navigate",
      to: "home",
      delay: 1500,
    });
  });

  it("explains what is missing", () => {
    expect(buildLink("a/b", { ...blank }, null)).toBe("Choose the screen to go to");
    expect(buildLink("a/b", { ...blank, action: "open-url" }, null)).toBe("Enter the address to open");
    expect(buildLink("a/b", { ...blank, action: "set-state" }, null)).toBe("Choose the state to show");
    expect(buildLink("a/b", { ...blank, on: "after-delay", to: "home", delay: "-1" }, null)).toBe("Enter the delay in milliseconds as a whole number");
    expect(buildLink("a/b", { ...blank, to: "home", transition: "push", duration: "x" }, null)).toBe("Enter the transition time in milliseconds as a whole number");
  });

  it("keeps the fields of an existing link that the form does not show", () => {
    const existing = { from: "a/b", on: "tap", action: "navigate", to: "home", delay: 300, transition: { type: "push", duration: 250 } };
    expect(buildLink("a/b", { ...blank, to: "settings", transition: "push", duration: "250" }, existing)).toEqual({
      op: "flow.link",
      from: "a/b",
      on: "tap",
      action: "navigate",
      to: "settings",
      transition: { type: "push", duration: 250 },
      delay: 300,
    });
  });

  it("builds the unlink delta", () => {
    expect(unlinkOps("login/title", "tap")).toEqual([{ op: "flow.unlink", from: "login/title", on: "tap" }]);
  });

  it("the first link of a project with no start also sets the start screen, in the same step", () => {
    const link = { op: "flow.link", from: "login/title", on: "tap", action: "back" };
    const plan = newLinkPlan(link, "link title on tap");
    const viewOf = (flowsFile: unknown) => ({ file: () => flowsFile, node: () => null });
    const withStart = { batch: [link, { op: "flow.start", screen: "login" }], label: "link title on tap" };
    expect(plan(viewOf(null))).toEqual(withStart);
    expect(plan(viewOf({ schema: "protodactyl/1", links: [] }))).toEqual(withStart);
    expect(plan(viewOf({ schema: "protodactyl/1", start: "home", links: [] }))).toEqual({ batch: [link], label: "link title on tap" });
  });

  it("plans an edit from the view, refuses when the link is gone and writes nothing when unchanged", () => {
    const form = { ...blank, to: "settings" };
    const view = { file: (path: string) => files[path] ?? null, node: () => null };
    files["flows.json"] = undefined;
    expect(linkPlan("login/title", "tap", form)(view)).toMatchObject({ refused: CHANGED_BY_ANOTHER });
    flows([{ from: "login/title", on: "tap", action: "navigate", to: "home" }]);
    expect(linkPlan("login/title", "tap", form)(view)).toEqual({
      batch: [{ op: "flow.link", from: "login/title", on: "tap", action: "navigate", to: "settings" }],
      label: "change tap link of title",
    });
    expect(linkPlan("login/title", "tap", { ...blank, to: "home" })(view)).toEqual({ batch: [], label: "change tap link of title" });
  });
});

describe("Interaction section", () => {
  beforeEach(() => {
    resetStore();
    for (const key of Object.keys(files)) delete files[key];
    flows([]);
    sendMock.mockReset();
    (sendPlan as unknown as ReturnType<typeof vi.fn>).mockClear();
    sendMock.mockResolvedValue({ ok: true, projectRev: "p1", changed: [], fileRevs: {}, entry: null });
    project.value = {
      projectRev: "p1",
      manifest: {},
      tokens: {},
      screens: { login: { id: "login", states: { error: {}, loading: {} } }, home: { id: "home", states: { empty: {} } }, sheet: { id: "sheet" } },
      components: {},
      flows: {},
      files: {},
      reports: [],
      imports: [],
      skipped: { reports: 0, imports: 0 },
    } as unknown as Project;
    host = document.createElement("div");
    document.body.appendChild(host);
  });

  afterEach(async () => {
    render(null, host);
    await wait(20);
    host.remove();
  });

  it("renders nothing for a component target", async () => {
    mount({ screen: "login", node: "title", state: null, component: "button" });
    await wait();
    expect(find("props-interaction")).toBeNull();
  });

  it("links a tap to a screen from the form fields", async () => {
    mount();
    await wait();
    expect(find("props-interaction")).not.toBeNull();
    await choose("interaction-action", "navigate");
    await choose("interaction-to", "home");
    await choose("interaction-transition", "push");
    await typeInto("interaction-duration", "250");
    await press("interaction-apply");
    expect(sent()).toEqual([
      [[{ op: "flow.link", from: "login/title", on: "tap", action: "navigate", to: "home", transition: { type: "push", duration: 250 } }], "link title on tap"],
    ]);
  });

  it("offers every screen and state as a target", async () => {
    mount();
    await wait();
    const options = Array.from(control<HTMLSelectElement>("interaction-to").options).map((option) => option.value);
    expect(options).toEqual(["", "home", "home@empty", "login", "login@error", "login@loading", "sheet"]);
  });

  it("links an overlay with its position", async () => {
    mount();
    await wait();
    await choose("interaction-action", "overlay");
    await choose("interaction-to", "sheet");
    await choose("interaction-position", "bottom");
    await press("interaction-apply");
    expect(sent()[0][0]).toEqual([{ op: "flow.link", from: "login/title", on: "tap", action: "overlay", to: "sheet", position: "bottom" }]);
  });

  it("links open-url, set-state and back", async () => {
    mount();
    await wait();
    await choose("interaction-action", "open-url");
    await typeInto("interaction-url", "https://example.com");
    await press("interaction-apply");
    expect(sent()[0][0]).toEqual([{ op: "flow.link", from: "login/title", on: "tap", action: "open-url", url: "https://example.com" }]);
    await choose("interaction-action", "set-state");
    expect(Array.from(control<HTMLSelectElement>("interaction-state").options).map((option) => option.value)).toEqual(["", "error", "loading"]);
    await choose("interaction-state", "loading");
    await press("interaction-apply");
    expect(sent()[1][0]).toEqual([{ op: "flow.link", from: "login/title", on: "tap", action: "set-state", state: "loading" }]);
    await choose("interaction-action", "back");
    expect(find("interaction-to")).toBeNull();
    await press("interaction-apply");
    expect(sent()[2][0]).toEqual([{ op: "flow.link", from: "login/title", on: "tap", action: "back" }]);
  });

  it("links an after-delay trigger with its delay", async () => {
    mount();
    await wait();
    expect(find("interaction-delay")).toBeNull();
    await choose("interaction-trigger", "after-delay");
    await choose("interaction-to", "home");
    await typeInto("interaction-delay", "1500");
    await press("interaction-apply");
    expect(sent()[0]).toEqual([
      [{ op: "flow.link", from: "login/title", on: "after-delay", action: "navigate", to: "home", delay: 1500 }],
      "link title on after-delay",
    ]);
  });

  it("explains a missing target without sending", async () => {
    mount();
    await wait();
    await press("interaction-apply");
    expect(sent()).toHaveLength(0);
    const alert = control("interaction-error");
    expect(alert.getAttribute("role")).toBe("alert");
    expect(alert.textContent).toContain("Choose the screen to go to");
    await choose("interaction-to", "home");
    expect(find("interaction-error")).toBeNull();
  });

  it("loads an existing link into the form and edits it from the view", async () => {
    flows([{ from: "login/title", on: "tap", action: "navigate", to: "home", delay: 300, transition: { type: "push", duration: 250 } }]);
    mount();
    await wait();
    expect(control<HTMLSelectElement>("interaction-to").value).toBe("home");
    expect(control<HTMLSelectElement>("interaction-transition").value).toBe("push");
    expect(control("interaction-link-tap").textContent).toContain("navigate");
    await choose("interaction-to", "sheet");
    await press("interaction-apply");
    expect(sent()).toEqual([
      [
        [{ op: "flow.link", from: "login/title", on: "tap", action: "navigate", to: "sheet", transition: { type: "push", duration: 250 }, delay: 300 }],
        "change tap link of title",
      ],
    ]);
  });

  it("refuses an edit when the link was removed meanwhile", async () => {
    flows([{ from: "login/title", on: "tap", action: "navigate", to: "home" }]);
    mount();
    await wait();
    await choose("interaction-to", "sheet");
    flows([]);
    await press("interaction-apply");
    expect(sent()).toHaveLength(0);
    expect(control("interaction-error").textContent).toContain(CHANGED_BY_ANOTHER);
  });

  it("sends nothing when the form already matches the link", async () => {
    flows([{ from: "login/title", on: "tap", action: "navigate", to: "home" }]);
    mount();
    await wait();
    await press("interaction-apply");
    expect(sent()).toHaveLength(0);
    expect(find("interaction-error")).toBeNull();
  });

  it("removes an interaction with an unlink delta", async () => {
    flows([{ from: "login/title", on: "tap", action: "navigate", to: "home" }]);
    mount();
    await wait();
    await press("interaction-remove");
    expect(sent()).toEqual([[[{ op: "flow.unlink", from: "login/title", on: "tap" }], "remove tap link of title"]]);
  });

  it("only offers remove when the trigger has a link", async () => {
    flows([{ from: "login/title", on: "long-press", action: "back" }]);
    mount();
    await wait();
    expect(find("interaction-remove")).toBeNull();
    await choose("interaction-trigger", "long-press");
    expect(find("interaction-remove")).not.toBeNull();
    expect(control<HTMLSelectElement>("interaction-action").value).toBe("back");
  });

  it("shows the server's refusal with its hint until the next change", async () => {
    sendMock.mockResolvedValueOnce({ ok: false, conflict: false, message: 'screen "nowhere" does not exist', code: "VALIDATION_FAILED", hint: "use one of: home, login", details: null });
    mount();
    await wait();
    await choose("interaction-to", "home");
    await press("interaction-apply");
    const alert = control("interaction-error");
    expect(alert.textContent).toContain('screen "nowhere" does not exist');
    expect(alert.textContent).toContain("use one of: home, login");
    control("interaction-apply").focus();
    await wait();
    expect(find("interaction-error")).not.toBeNull();
    await choose("interaction-action", "back");
    expect(find("interaction-error")).toBeNull();
  });

  it("goes back to the tap trigger when another node is selected", async () => {
    mount({ screen: "login", node: "title", state: null });
    await wait();
    await choose("interaction-trigger", "long-press");
    expect(control<HTMLSelectElement>("interaction-trigger").value).toBe("long-press");
    mount({ screen: "login", node: "other", state: null });
    await wait();
    expect(control<HTMLSelectElement>("interaction-trigger").value).toBe("tap");
  });

  it("works for a node that a state added", async () => {
    mount({ screen: "login", node: "skeleton", state: "loading" });
    await wait();
    await choose("interaction-to", "home");
    await press("interaction-apply");
    expect(sent()[0][0]).toEqual([{ op: "flow.link", from: "login/skeleton", on: "tap", action: "navigate", to: "home" }]);
  });
});
