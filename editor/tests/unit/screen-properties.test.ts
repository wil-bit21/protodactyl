import { h, render } from "preact";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Project } from "../../src/api";
import { send, sendPlan } from "../../src/ops";
import type { PlanOutcome } from "../../src/ops";
import { currentLayout } from "../../src/panels/layout-state";
import { ScreenProperties, rawFor } from "../../src/panels/ScreenProperties";
import { StateNotice } from "../../src/panels/properties/interaction";
import { goneState, nextStatusBar, setScreenLabel, setScreenOps, statusBarPlan } from "../../src/panels/screens-edit";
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

const DEVICES = [
  { id: "pixel-8", width: 412, height: 915, density: 2.625, platform: "android", statusBar: 24, navBar: 48, source: "builtin", effectiveCutout: "punch-hole", effectiveNavStyle: "gesture" },
  { id: "iphone-15", width: 393, height: 852, density: 3, platform: "ios", statusBar: 59, source: "builtin", effectiveCutout: "dynamic-island", effectiveNavStyle: "none" },
  { id: "kiosk", width: 800, height: 1280, density: 1.5, platform: "android", source: "project", effectiveCutout: "none", effectiveNavStyle: "none" },
];

function screenFile(extra: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    schema: "protodactyl/1",
    id: "login",
    name: "Log in",
    device: "pixel-8",
    mode: "light",
    notes: "First launch",
    root: { id: "root", type: "frame", children: [{ id: "title", type: "text", text: "Hi" }] },
    states: { error: { statusBar: "dark-content", overrides: [] }, loading: { overrides: [] } },
    ...extra,
  };
}

let host: HTMLElement;
let fetchMock: ReturnType<typeof vi.fn>;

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
const sent = () => sendMock.mock.calls as [Record<string, unknown>[], string][];

function load(doc: Record<string, unknown> | null = screenFile()) {
  if (doc) files["screens/login.json"] = doc;
  project.value = {
    projectRev: "p1",
    manifest: { defaultDevice: "pixel-8", devices: [DEVICES[2]] },
    tokens: { $modes: ["light", "dark"] },
    screens: { login: { id: "login" } },
    components: {},
    flows: null,
    files: doc ? { "screens/login.json": doc } : {},
    reports: [],
    imports: [],
    skipped: { reports: 0, imports: 0 },
  } as unknown as Project;
}

async function mount(screen = "login", state: string | null = null) {
  render(h(ScreenProperties, { screen, state }), host);
  await wait(150);
}

describe("screen properties", () => {
  beforeEach(() => {
    resetStore();
    currentLayout.value = null;
    for (const key of Object.keys(files)) delete files[key];
    sendMock.mockReset();
    (sendPlan as unknown as ReturnType<typeof vi.fn>).mockClear();
    sendMock.mockResolvedValue({ ok: true, projectRev: "p2", changed: [], fileRevs: {}, entry: null });
    fetchMock = vi.fn(async () => new Response(JSON.stringify(DEVICES), { status: 200 }));
    vi.stubGlobal("fetch", fetchMock);
    load();
    host = document.createElement("div");
    document.body.appendChild(host);
  });

  afterEach(async () => {
    render(null, host);
    await wait(20);
    host.remove();
    vi.unstubAllGlobals();
  });

  it("keeps the screen read-outs and the root test id", async () => {
    currentLayout.value = { screen: "login", state: null, layout: { statusBar: "auto" } } as never;
    await mount();
    const root = control("inspector-screen");
    expect(root.querySelector(".node-id")?.textContent).toBe("login");
    expect(control("screen-name").textContent).toBe("Log in");
    expect(control("inspector-status-bar").querySelector(".field-value")?.textContent).toBe("auto");
    expect(root.textContent).toContain("Select a layer or click the canvas");
  });

  it("fills the device picker from /api/devices with built-in and custom devices", async () => {
    await mount();
    expect(fetchMock).toHaveBeenCalledWith("/api/devices", expect.anything());
    const options = Array.from(control<HTMLSelectElement>("screen-device").options).map((option) => [option.value, option.textContent]);
    expect(options).toEqual([
      ["", "Project default (pixel-8)"],
      ["pixel-8", "pixel-8 \u00b7 412\u00d7915"],
      ["iphone-15", "iphone-15 \u00b7 393\u00d7852"],
      ["kiosk", "kiosk \u00b7 800\u00d71280 \u00b7 custom"],
    ]);
    expect(control<HTMLSelectElement>("screen-device").value).toBe("pixel-8");
    const facts = control("screen-device-facts").textContent ?? "";
    expect(facts).toContain("412\u00d7915");
    expect(facts).toContain("android");
    expect(facts).toContain("punch-hole");
    expect(facts).toContain("gesture");
  });

  it("keeps the current device when the list cannot be loaded", async () => {
    fetchMock.mockResolvedValue(new Response("{}", { status: 500 }));
    await mount();
    const options = Array.from(control<HTMLSelectElement>("screen-device").options).map((option) => option.value);
    expect(options).toContain("pixel-8");
    expect(control("screen-device-note").textContent).toContain("device list");
  });

  it("writes the device, the mode and a cleared value as screen.set deltas", async () => {
    await mount();
    await choose("screen-device", "iphone-15");
    await choose("screen-mode", "dark");
    await choose("screen-mode", "");
    await choose("screen-device", "");
    expect(sent()).toEqual([
      [[{ op: "screen.set", screen: "login", set: { device: "iphone-15" } }], "change device of login"],
      [[{ op: "screen.set", screen: "login", set: { mode: "dark" } }], "change mode of login"],
      [[{ op: "screen.set", screen: "login", set: { mode: null } }], "change mode of login"],
      [[{ op: "screen.set", screen: "login", set: { device: null } }], "change device of login"],
    ]);
  });

  it("writes notes when the field is left and clears them when emptied", async () => {
    await mount();
    const field = control<HTMLTextAreaElement>("screen-notes");
    expect(field.value).toBe("First launch");
    field.value = "After logout";
    field.dispatchEvent(new Event("input", { bubbles: true }));
    await wait();
    field.dispatchEvent(new Event("blur"));
    await wait();
    expect(sent()).toEqual([[[{ op: "screen.set", screen: "login", set: { notes: "After logout" } }], "change notes of login"]]);
    field.value = "";
    field.dispatchEvent(new Event("input", { bubbles: true }));
    await wait();
    field.dispatchEvent(new Event("blur"));
    await wait();
    expect(sent()[1][0]).toEqual([{ op: "screen.set", screen: "login", set: { notes: null } }]);
  });

  it("reverts typed notes on Escape and sends nothing for an unchanged field", async () => {
    await mount();
    const field = control<HTMLTextAreaElement>("screen-notes");
    field.value = "changed";
    field.dispatchEvent(new Event("input", { bubbles: true }));
    await wait();
    field.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    await wait();
    expect(control<HTMLTextAreaElement>("screen-notes").value).toBe("First launch");
    field.dispatchEvent(new Event("blur"));
    await wait();
    expect(sent()).toHaveLength(0);
  });

  it("writes a single status bar style and clears it", async () => {
    load(screenFile({ statusBar: "auto" }));
    await mount();
    await choose("screen-status-bar", "light-content");
    await choose("screen-status-bar", "");
    expect(sent()).toEqual([
      [[{ op: "screen.set", screen: "login", set: { statusBar: "light-content" } }], "change status bar of login"],
      [[{ op: "screen.set", screen: "login", set: { statusBar: null } }], "change status bar of login"],
    ]);
  });

  it("turns on one style per mode from the current style and edits one mode", async () => {
    load(screenFile({ statusBar: "dark-content" }));
    await mount();
    const toggle = control<HTMLInputElement>("screen-status-bar-per-mode");
    toggle.checked = true;
    toggle.dispatchEvent(new Event("change", { bubbles: true }));
    await wait();
    expect(sent()[0]).toEqual([
      [{ op: "screen.set", screen: "login", set: { statusBar: { light: "dark-content", dark: "dark-content" } } }],
      "change status bar of login",
    ]);
  });

  it("builds a per-mode edit from the view so another mode's style is kept", async () => {
    load(screenFile({ statusBar: { light: "dark-content", dark: "light-content" } }));
    await mount();
    expect(control<HTMLSelectElement>("screen-status-bar-light").value).toBe("dark-content");
    expect(control<HTMLSelectElement>("screen-status-bar-dark").value).toBe("light-content");
    files["screens/login.json"] = screenFile({ statusBar: { light: "dark-content", dark: "auto" } });
    await choose("screen-status-bar-light", "light-content");
    expect(sent()[0][0]).toEqual([{ op: "screen.set", screen: "login", set: { statusBar: { light: "light-content", dark: "auto" } } }]);
  });

  it("turns per-mode off to the first mode's style", async () => {
    load(screenFile({ statusBar: { light: "dark-content", dark: "light-content" } }));
    await mount();
    const toggle = control<HTMLInputElement>("screen-status-bar-per-mode");
    toggle.checked = false;
    toggle.dispatchEvent(new Event("change", { bubbles: true }));
    await wait();
    expect(sent()[0][0]).toEqual([{ op: "screen.set", screen: "login", set: { statusBar: "dark-content" } }]);
  });

  it("offers only the status bar for a state and writes it with screen.put from the view", async () => {
    await mount("login", "error");
    expect(find("screen-device")).toBeNull();
    expect(find("screen-mode")).toBeNull();
    expect(find("screen-notes")).toBeNull();
    expect(control("screen-state-note").textContent).toContain("@error");
    expect(control<HTMLSelectElement>("screen-status-bar").value).toBe("dark-content");
    files["screens/login.json"] = screenFile({
      root: { id: "root", type: "frame", children: [{ id: "title", type: "text", text: "Changed by an agent" }] },
    });
    await choose("screen-status-bar", "light-content");
    const batch = sent()[0][0] as Record<string, any>[];
    expect(batch).toHaveLength(1);
    expect(batch[0].op).toBe("screen.put");
    expect(batch[0].screen.root.children[0].text).toBe("Changed by an agent");
    expect(batch[0].screen.states.error).toEqual({ statusBar: "light-content", overrides: [] });
    expect(batch[0].screen.states.loading).toEqual({ overrides: [] });
    expect(batch[0].screen.name).toBe("Log in");
    expect(sent()[0][1]).toBe("change status bar of login in @error");
  });

  it("removes a state's status bar when cleared and writes per mode for a state", async () => {
    await mount("login", "error");
    await choose("screen-status-bar", "");
    expect((sent()[0][0][0] as Record<string, any>).screen.states.error).toEqual({ overrides: [] });
    const toggle = control<HTMLInputElement>("screen-status-bar-per-mode");
    toggle.checked = true;
    toggle.dispatchEvent(new Event("change", { bubbles: true }));
    await wait();
    expect((sent()[1][0][0] as Record<string, any>).screen.states.error.statusBar).toEqual({ light: "dark-content", dark: "dark-content" });
  });

  it("refuses a state status bar edit when the state is gone", async () => {
    await mount("login", "error");
    files["screens/login.json"] = screenFile({ states: { loading: { overrides: [] } } });
    await choose("screen-status-bar", "light-content");
    expect(sent()).toHaveLength(0);
    expect(control("screen-error-statusBar").getAttribute("role")).toBe("alert");
    expect(control("screen-error-statusBar").textContent).toContain(CHANGED_BY_ANOTHER);
  });

  it("shows a server refusal under the field until the next change or a different selection", async () => {
    sendMock.mockResolvedValueOnce({ ok: false, conflict: false, message: 'device "x" is not defined', code: "DEVICE_NOT_FOUND", hint: "run device list", details: null });
    await mount();
    await choose("screen-device", "kiosk");
    const alert = control("screen-error-device");
    expect(alert.getAttribute("role")).toBe("alert");
    expect(alert.textContent).toContain('device "x" is not defined');
    expect(alert.textContent).toContain("run device list");
    control("screen-notes").focus();
    await wait();
    expect(find("screen-error-device")).not.toBeNull();
    await choose("screen-mode", "dark");
    expect(find("screen-error-device")).toBeNull();
    sendMock.mockResolvedValueOnce({ ok: false, conflict: false, message: "bad", code: null, hint: null, details: null });
    await choose("screen-mode", "dark");
    expect(find("screen-error-mode")).not.toBeNull();
    files["screens/home.json"] = screenFile({ id: "home" });
    await mount("home");
    expect(find("screen-error-mode")).toBeNull();
  });
});

describe("screen edit plans", () => {
  it("builds set ops and labels", () => {
    expect(setScreenOps("login", "statusBar", { light: "auto" })).toEqual([{ op: "screen.set", screen: "login", set: { statusBar: { light: "auto" } } }]);
    expect(setScreenLabel("login", "statusBar")).toBe("change status bar of login");
    expect(setScreenLabel("login", "notes")).toBe("change notes of login");
  });

  it("computes the next status bar", () => {
    const modes = ["light", "dark"];
    expect(nextStatusBar("auto", { kind: "style", style: "light-content" }, modes)).toBe("light-content");
    expect(nextStatusBar(undefined, { kind: "mode", mode: "dark", style: "light-content" }, modes)).toEqual({ light: "auto", dark: "light-content" });
    expect(nextStatusBar({ light: "auto" }, { kind: "per-mode", on: true }, modes)).toEqual({ light: "auto" });
    expect(nextStatusBar(undefined, { kind: "per-mode", on: false }, modes)).toBeNull();
    expect(nextStatusBar({ dark: "light-content" }, { kind: "per-mode", on: false }, modes)).toBe("light-content");
  });

  it("writes nothing when the view already holds the requested status bar", () => {
    const view = { file: () => screenFile({ statusBar: "auto" }), node: () => null };
    expect(statusBarPlan("login", null, { kind: "style", style: "auto" }, ["light", "dark"])(view)).toEqual({ batch: [], label: "change status bar of login" });
    expect(statusBarPlan("ghost", null, { kind: "style", style: "auto" }, ["light", "dark"])({ file: () => null, node: () => null })).toMatchObject({ refused: CHANGED_BY_ANOTHER });
  });
});

describe("raw node in a state", () => {
  const file = {
    root: { id: "root", type: "frame", children: [{ id: "title", type: "text", text: "Hi" }] },
    states: { loading: { overrides: [{ target: "title", set: { text: "Loading" } }, { op: "add", target: "root", node: { id: "skeleton", type: "rect" } }] } },
  };

  it("returns the base node with no state and the state's node with one", () => {
    expect(rawFor(file, null, "title")).toMatchObject({ text: "Hi" });
    expect(rawFor(file, null, "skeleton")).toBeNull();
    expect(rawFor(file, "loading", "title")).toMatchObject({ text: "Loading" });
    expect(rawFor(file, "loading", "skeleton")).toMatchObject({ type: "rect" });
    expect(rawFor(file, "gone", "title")).toBeNull();
    expect(rawFor(undefined, "loading", "title")).toBeNull();
  });
});

describe("state notice", () => {
  it("names the state being edited and stays out of the way otherwise", async () => {
    const box = document.createElement("div");
    document.body.appendChild(box);
    render(h(StateNotice, { target: { screen: "login", node: "title", state: "loading" } }), box);
    await wait();
    const note = box.querySelector('[data-testid="properties-state-note"]');
    expect(note?.getAttribute("role")).toBe("note");
    expect(note?.textContent).toContain("@loading");
    expect(note?.textContent).toContain("overrides");
    render(h(StateNotice, { target: { screen: "login", node: "title", state: null } }), box);
    await wait();
    expect(box.querySelector('[data-testid="properties-state-note"]')).toBeNull();
    render(h(StateNotice, { target: { screen: "login", node: "title", state: "loading", component: "button" } }), box);
    await wait();
    expect(box.querySelector('[data-testid="properties-state-note"]')).toBeNull();
    render(null, box);
    box.remove();
  });
});

describe("screen properties after a state is removed and while writing", () => {
  beforeEach(() => {
    resetStore();
    currentLayout.value = null;
    goneState.value = null;
    for (const key of Object.keys(files)) delete files[key];
    sendMock.mockReset();
    sendMock.mockResolvedValue({ ok: true, projectRev: "p2", changed: [], fileRevs: {}, entry: null });
    vi.stubGlobal("fetch", vi.fn(async () => new Response(JSON.stringify(DEVICES), { status: 200 })));
    load();
    host = document.createElement("div");
    document.body.appendChild(host);
  });

  afterEach(async () => {
    render(null, host);
    await wait(20);
    host.remove();
    vi.unstubAllGlobals();
  });

  it("shows the ruled sentence where the person was working when an edit was refused", async () => {
    goneState.value = { screen: "login", state: "error", refused: true };
    await mount();
    const alert = control("screen-state-gone");
    expect(alert.getAttribute("role")).toBe("alert");
    expect(alert.textContent).toContain(CHANGED_BY_ANOTHER);
    expect(alert.textContent).toContain("@error");
  });

  it("says only that the state was removed when no edit was refused", async () => {
    goneState.value = { screen: "login", state: "error", refused: false };
    await mount();
    const alert = control("screen-state-gone");
    expect(alert.getAttribute("role")).toBe("alert");
    expect(alert.textContent).toContain("The state @error was removed");
    expect(alert.textContent).not.toContain("Your edit was not applied");
    expect(alert.textContent).not.toContain(CHANGED_BY_ANOTHER);
  });

  it("says the state does not exist, not that it was removed, when it never existed", async () => {
    goneState.value = { screen: "login", state: "ghost", refused: false, never: true };
    await mount();
    const alert = control("screen-state-gone");
    expect(alert.textContent).toContain("This screen has no state called @ghost; the base screen is shown.");
    expect(alert.textContent).not.toContain("removed");
  });

  it("does not show it for another screen or while a state is selected", async () => {
    goneState.value = { screen: "home", state: "error", refused: true };
    await mount();
    expect(find("screen-state-gone")).toBeNull();
    goneState.value = { screen: "login", state: "error", refused: true };
    await mount("login", "loading");
    expect(find("screen-state-gone")).toBeNull();
  });

  it("runs a second edit made while the first is being written, after it", async () => {
    let finish: (value: unknown) => void = () => {};
    sendMock.mockImplementationOnce(() => new Promise((resolve) => (finish = resolve)));
    await mount();
    await choose("screen-mode", "dark");
    await choose("screen-device", "iphone-15");
    expect(sent()).toHaveLength(1);
    finish({ ok: true, projectRev: "p2", changed: [], fileRevs: {}, entry: null });
    await wait(20);
    expect(sent()).toHaveLength(2);
    expect(sent()[1][0]).toEqual([{ op: "screen.set", screen: "login", set: { device: "iphone-15" } }]);
  });
});
