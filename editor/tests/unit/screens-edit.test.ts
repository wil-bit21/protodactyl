import { h, render } from "preact";
import { act } from "preact/test-utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Project } from "../../src/api";
import { send, sendPlan } from "../../src/ops";
import type { PlanOutcome, View } from "../../src/ops";
import { Screens } from "../../src/panels/Screens";
import {
  addScreenPlan,
  addStateOps,
  addStatePlan,
  goneState,
  nextFreeId,
  removeScreenOps,
  removeStateOps,
  renameScreenOps,
  startOps,
  startRef,
} from "../../src/panels/screens-edit";
import { CHANGED_BY_ANOTHER } from "../../src/refusal";
import { refusedState } from "../../src/state-overrides";
import { ContextMenu } from "../../src/shell/ContextMenu";
import { project, resetStore, select, selection } from "../../src/store";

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

vi.mock("../../src/renderer", () => ({ renderer: { ready: () => false, idle: async () => {}, apply: () => ({}) } }));

const viewOf = (): View => ({ file: (path: string) => files[path] ?? null, node: () => null });

const wait = (ms = 0) => new Promise((resolve) => setTimeout(resolve, ms));

describe("screen and state plans", () => {
  beforeEach(() => {
    for (const key of Object.keys(files)) delete files[key];
  });

  it("finds the next free id", () => {
    expect(nextFreeId("screen", () => false)).toBe("screen-1");
    expect(nextFreeId("screen", (id) => id === "screen-1" || id === "screen-2")).toBe("screen-3");
    expect(nextFreeId("state", (id) => id === "state-2")).toBe("state-1");
  });

  it("adds a screen with the next free id from the view", () => {
    files["screens/screen-1.json"] = { id: "screen-1" };
    files["screens/screen-2.json"] = { id: "screen-2" };
    expect(addScreenPlan()(viewOf())).toEqual({ batch: [{ op: "screen.add", id: "screen-3" }], label: "add screen screen-3" });
  });

  it("picks the id again when the view changes between evaluations", () => {
    const plan = addScreenPlan();
    expect((plan(viewOf()) as { batch: Record<string, unknown>[] }).batch[0].id).toBe("screen-1");
    files["screens/screen-1.json"] = { id: "screen-1" };
    expect((plan(viewOf()) as { batch: Record<string, unknown>[] }).batch[0].id).toBe("screen-2");
  });

  it("adds a state with the next free name from the view and refuses when the screen is gone", () => {
    files["screens/login.json"] = { id: "login", states: { "state-1": { overrides: [] }, error: { overrides: [] } } };
    expect(addStatePlan("login")(viewOf())).toEqual({
      batch: [{ op: "state.add", screen: "login", state: "state-2" }],
      label: "add state state-2 to login",
    });
    expect(addStatePlan("ghost")(viewOf())).toMatchObject({ refused: CHANGED_BY_ANOTHER });
  });

  it("builds the deltas for typed names", () => {
    expect(addStateOps("login", "empty")).toEqual([{ op: "state.add", screen: "login", state: "empty" }]);
    expect(renameScreenOps("login", "signin")).toEqual([{ op: "screen.rename", id: "login", to: "signin" }]);
    expect(removeScreenOps("login", false)).toEqual([{ op: "screen.rm", id: "login" }]);
    expect(removeScreenOps("login", true)).toEqual([{ op: "screen.rm", id: "login", cascade: true }]);
    expect(removeStateOps("login", "error", false)).toEqual([{ op: "state.rm", screen: "login", state: "error" }]);
    expect(removeStateOps("login", "error", true)).toEqual([{ op: "state.rm", screen: "login", state: "error", cascade: true }]);
    expect(startOps("login", null)).toEqual([{ op: "flow.start", screen: "login" }]);
    expect(startOps("login", "error")).toEqual([{ op: "flow.start", screen: "login@error" }]);
    expect(startRef("login", "error")).toBe("login@error");
  });
});

describe("Screens panel", () => {
  let host: HTMLElement;

  const sendMock = send as unknown as ReturnType<typeof vi.fn>;
  const find = (testid: string) => host.querySelector(`[data-testid="${testid}"]`) as HTMLElement | null;
  const control = (testid: string) => {
    const found = find(testid);
    if (!found) throw new Error(`no ${testid}`);
    return found;
  };
  const press = async (testid: string) => {
    control(testid).click();
    await wait();
  };
  const typeInto = async (testid: string, value: string) => {
    const input = control(testid) as HTMLInputElement;
    input.value = value;
    input.dispatchEvent(new Event("input", { bubbles: true }));
    await wait();
  };
  const sent = () => sendMock.mock.calls as [Record<string, unknown>[], string][];

  beforeEach(() => {
    resetStore();
    for (const key of Object.keys(files)) delete files[key];
    sendMock.mockReset();
    (sendPlan as unknown as ReturnType<typeof vi.fn>).mockClear();
    sendMock.mockResolvedValue({ ok: true, projectRev: "p1", changed: [], fileRevs: {}, entry: null });
    project.value = {
      projectRev: "p1",
      manifest: {},
      tokens: {},
      screens: { login: { id: "login", states: { error: {}, loading: {} } }, home: { id: "home" } },
      components: {},
      flows: { schema: "protodactyl/1", start: "login", links: [] },
      files: {},
      reports: [],
      imports: [],
      skipped: { reports: 0, imports: 0 },
    } as unknown as Project;
    files["screens/login.json"] = { id: "login", states: { error: { overrides: [] }, loading: { overrides: [] } } };
    files["screens/home.json"] = { id: "home" };
    select({ screen: "login", state: null, node: null });
    host = document.createElement("div");
    document.body.appendChild(host);
    render(h(Screens, {}), host);
  });

  afterEach(async () => {
    render(null, host);
    await wait(20);
    host.remove();
  });

  it("marks the start screen", async () => {
    await wait();
    expect(control("screen-login").textContent).toContain("start");
    expect(control("screen-home").textContent).not.toContain("start");
  });

  it("opens on the start screen, in its state, when nothing is selected", async () => {
    project.value = { ...project.value!, screens: { about: { id: "about" }, ...project.value!.screens }, flows: { schema: "protodactyl/1", start: "login@error", links: [] } };
    select({ screen: null, state: null, node: null });
    render(null, host);
    render(h(Screens, {}), host);
    await vi.waitFor(() => expect(selection.value).toMatchObject({ screen: "login", state: "error" }));
  });

  it("renames with a double-click and with F2", async () => {
    control("screen-login").dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    await wait();
    expect((control("screens-rename-input") as HTMLInputElement).value).toBe("login");
    select({ screen: "home", state: null, node: null });
    await wait();
    host.querySelector('[role="listbox"]')!.dispatchEvent(new KeyboardEvent("keydown", { key: "F2", bubbles: true, cancelable: true }));
    await wait();
    expect((control("screens-rename-input") as HTMLInputElement).value).toBe("home");
  });

  it("offers a menu on a screen and on a state, for the row under the pointer", async () => {
    const menuHost = document.createElement("div");
    document.body.appendChild(menuHost);
    render(h(ContextMenu, {}), menuHost);
    const open = async (testid: string) => {
      control(testid).dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
      await wait(10);
      return [...menuHost.querySelectorAll(".context-label")].map((label) => label.textContent);
    };
    expect(await open("screen-home")).toEqual(["Play from here", "Add state", "Rename", "Start here", "Delete"]);
    expect(selection.value.screen).toBe("home");
    expect(await open("screen-login")).toEqual(["Play from here", "Add state", "Rename", "Delete"]);
    expect(await open("state-login@error")).toEqual(["Play from here", "Add state", "Start here", "Delete"]);
    menuHost.querySelector<HTMLElement>('[data-testid="menu-delete"]')!.click();
    await wait();
    expect(sent()[0][0]).toEqual([{ op: "state.rm", screen: "login", state: "error" }]);
    render(null, menuHost);
    menuHost.remove();
  });

  it("adds a screen with the next free id and selects it", async () => {
    sendMock.mockResolvedValue({ ok: true, projectRev: "p2", changed: ["screens/screen-1.json"], fileRevs: {}, entry: null });
    await press("screens-add-screen");
    expect(sent()).toEqual([[[{ op: "screen.add", id: "screen-1" }], "add screen screen-1"]]);
    expect(selection.value).toMatchObject({ screen: "screen-1", state: null, node: null });
  });

  it("adds a state with a typed name and selects it", async () => {
    await press("screens-add-state");
    await typeInto("screens-state-name", "empty");
    await press("screens-state-submit");
    expect(sent()).toEqual([[[{ op: "state.add", screen: "login", state: "empty" }], "add state empty to login"]]);
    expect(selection.value).toMatchObject({ screen: "login", state: "empty" });
    expect(find("screens-state-name")).toBeNull();
  });

  it("adds a state with a generated name when the name is left empty", async () => {
    await press("screens-add-state");
    await press("screens-state-submit");
    expect(sent()).toEqual([[[{ op: "state.add", screen: "login", state: "state-1" }], "add state state-1 to login"]]);
    expect(selection.value).toMatchObject({ screen: "login", state: "state-1" });
  });

  it("submits the state name with Enter", async () => {
    await press("screens-add-state");
    await typeInto("screens-state-name", "empty");
    control("screens-state-name").dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    await wait();
    expect(sent()).toHaveLength(1);
  });

  it("renames the selected screen", async () => {
    await press("screens-rename");
    expect((control("screens-rename-input") as HTMLInputElement).value).toBe("login");
    await typeInto("screens-rename-input", "signin");
    await press("screens-rename-submit");
    expect(sent()).toEqual([[[{ op: "screen.rename", id: "login", to: "signin" }], "rename screen login to signin"]]);
    expect(selection.value).toMatchObject({ screen: "signin", state: null });
  });

  it("deletes the selected state", async () => {
    select({ screen: "login", state: "error", node: null });
    await wait();
    await press("screens-delete");
    expect(sent()).toEqual([[[{ op: "state.rm", screen: "login", state: "error" }], "delete state error of login"]]);
    expect(selection.value).toMatchObject({ screen: "login", state: null });
  });

  it("deletes the selected screen and selects a neighbour", async () => {
    select({ screen: "login", state: null, node: null });
    await wait();
    await press("screens-delete");
    expect(sent()).toEqual([[[{ op: "screen.rm", id: "login" }], "delete screen login"]]);
    expect(selection.value.screen).toBe("home");
  });

  it("offers Remove anyway and says in plain words what refers to the screen and what goes", async () => {
    files["flows.json"] = {
      schema: "protodactyl/1",
      start: "login",
      links: [{ from: "home/go", on: "tap", action: "navigate", to: "login" }],
    };
    sendMock.mockResolvedValueOnce({
      ok: false,
      conflict: false,
      message: 'screen "login" is still referenced',
      code: "REFERENCED",
      hint: "re-run with --cascade (or set \"cascade\": true in apply)",
      details: { references: ["flows.json links[0].to", "flows.json start"] },
    });
    await press("screens-delete");
    const alert = control("screens-error");
    expect(alert.getAttribute("role")).toBe("alert");
    expect(alert.textContent).toContain("login is still used by");
    expect(alert.textContent).toContain("the tap link from home/go");
    expect(alert.textContent).toContain("the start screen");
    expect(alert.textContent).toContain("Remove anyway");
    expect(alert.textContent).toContain("1 link");
    expect(alert.textContent).not.toContain("--cascade");
    expect(alert.textContent).not.toContain("cascade");
    expect(selection.value.screen).toBe("login");
    await press("screens-remove-anyway");
    expect(sent()[1]).toEqual([[{ op: "screen.rm", id: "login", cascade: true }], "delete screen login and its links"]);
    expect(find("screens-error")).toBeNull();
  });

  it("falls back to the base screen when the selected state is removed by someone else", async () => {
    await act(() => select({ screen: "login", state: "error", node: "title" }));
    expect(selection.value.state).toBe("error");
    await act(() => {
      project.value = {
        ...(project.value as Project),
        projectRev: "p2",
        screens: { login: { id: "login", states: { loading: {} } }, home: { id: "home" } },
      } as unknown as Project;
    });
    expect(selection.value).toMatchObject({ screen: "login", state: null, node: null });
    expect(goneState.value).toEqual({ screen: "login", state: "error", refused: false });
    await act(() => select({ screen: "home", state: null, node: null }));
    expect(goneState.value).toBeNull();
  });

  it("says the edit was refused when a refusal for that state came first", async () => {
    await act(() => select({ screen: "login", state: "error", node: "title" }));
    refusedState.value = { screen: "login", state: "error" };
    project.value = {
      ...(project.value as Project),
      projectRev: "p2",
      screens: { login: { id: "login", states: { loading: {} } }, home: { id: "home" } },
    } as unknown as Project;
    await vi.waitFor(() => expect(goneState.value).toEqual({ screen: "login", state: "error", refused: true }), { timeout: 5000 });
    expect(refusedState.value).toBeNull();
  });

  it("falls back to the base screen when opened on a state that does not exist", async () => {
    await act(() => select({ screen: "login", state: "ghost", node: null }));
    expect(selection.value).toMatchObject({ screen: "login", state: null, node: null });
    expect(goneState.value).toEqual({ screen: "login", state: "ghost", refused: false, never: true });
  });

  it("says removed, not never there, for a state the project had earlier in this session", async () => {
    await act(() => select({ screen: "login", state: "loading", node: null }));
    await act(() => {
      project.value = {
        ...(project.value as Project),
        projectRev: "p2",
        screens: { login: { id: "login", states: { loading: {} } }, home: { id: "home" } },
      } as unknown as Project;
    });
    expect(selection.value.state).toBe("loading");
    await act(() => select({ screen: "login", state: "error", node: null }));
    expect(selection.value).toMatchObject({ screen: "login", state: null, node: null });
    expect(goneState.value).toMatchObject({ screen: "login", state: "error", refused: false });
    expect(goneState.value?.never).toBeUndefined();
  });

  it("does not fall back while a state this panel just added is not in the project yet", async () => {
    await press("screens-add-state");
    await typeInto("screens-state-name", "offline");
    await press("screens-state-submit");
    await wait(120);
    expect(selection.value).toMatchObject({ screen: "login", state: "offline" });
    project.value = {
      ...(project.value as Project),
      projectRev: "p2",
      screens: { login: { id: "login", states: { error: {}, loading: {}, offline: {} } }, home: { id: "home" } },
    } as unknown as Project;
    await wait(120);
    expect(selection.value).toMatchObject({ screen: "login", state: "offline" });
    expect(goneState.value).toBeNull();
  });

  it("runs a second action made while the first is being written, after it", async () => {
    let finish: (value: unknown) => void = () => {};
    sendMock.mockImplementationOnce(() => new Promise((resolve) => (finish = resolve)));
    await press("screens-start");
    select({ screen: "home", state: null, node: null });
    await wait();
    await press("screens-start");
    expect(sent()).toHaveLength(1);
    finish({ ok: true, projectRev: "p2", changed: [], fileRevs: {}, entry: null });
    await wait(20);
    expect(sent()).toHaveLength(2);
    expect(sent()[1][0]).toEqual([{ op: "flow.start", screen: "home" }]);
  });

  it("keeps an error until the person acts again or the selection changes", async () => {
    sendMock.mockResolvedValueOnce({ ok: false, conflict: true, currentRev: null, message: CHANGED_BY_ANOTHER });
    await press("screens-delete");
    expect(control("screens-error").textContent).toContain(CHANGED_BY_ANOTHER);
    control("screens-add-screen").focus();
    await wait();
    expect(find("screens-error")).not.toBeNull();
    select({ screen: "home", state: null, node: null });
    await wait();
    expect(find("screens-error")).toBeNull();
  });

  it("marks a screen or a state as where the flow starts", async () => {
    select({ screen: "home", state: null, node: null });
    await wait();
    await press("screens-start");
    expect(sent()[0]).toEqual([[{ op: "flow.start", screen: "home" }], "start the flow at home"]);
    select({ screen: "login", state: "error", node: null });
    await wait();
    await press("screens-start");
    expect(sent()[1]).toEqual([[{ op: "flow.start", screen: "login@error" }], "start the flow at login@error"]);
  });

  it("disables the screen actions when nothing is selected", async () => {
    project.value = { ...(project.value as Project), screens: {} };
    await wait(120);
    select({ screen: null, state: null, node: null });
    await wait();
    expect((control("screens-add-state") as HTMLButtonElement).disabled).toBe(true);
    expect((control("screens-delete") as HTMLButtonElement).disabled).toBe(true);
    expect((control("screens-add-screen") as HTMLButtonElement).disabled).toBe(false);
  });
});
