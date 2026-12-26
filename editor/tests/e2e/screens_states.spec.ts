import { expect, test, type Page } from "@playwright/test";
import { cleanup, copyFixture, runCli, startServer, type RunningServer } from "./support/server";
import {
  baseNode,
  editScreen,
  enter,
  holdableSocket,
  type Json,
  flowsBytes,
  openScreen,
  overridesOf,
  readFlows,
  readScreen,
  screenBytes,
  screenExists,
  selectLayer,
  shot,
} from "./support/states";

let server: RunningServer | null = null;
let project: string | null = null;

test.beforeEach(async () => {
  project = copyFixture("basic");
  server = await startServer(project);
});

test.afterEach(() => {
  cleanup(server, project);
  server = null;
  project = null;
});

const url = () => server!.url;
const dir = () => project!;

async function leaveField(page: Page): Promise<void> {
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
}

test("add_screen_and_state", async ({ page }) => {
  await openScreen(page, url(), "login");
  await page.getByTestId("screens-add-screen").click();
  await expect.poll(() => screenExists(dir(), "screen-1")).toBe(true);
  await expect(page.getByTestId("screen-picker")).toHaveValue("screen-1");
  await expect(page.getByTestId("screen-screen-1")).toHaveAttribute("aria-selected", "true");

  await page.getByTestId("screens-add-state").click();
  await expect(page.getByTestId("screens-state-name")).toBeFocused();
  await page.getByTestId("screens-state-name").fill("empty");
  await shot(page, "task-6b-screens-panel.png");
  await page.getByTestId("screens-state-name").press("Enter");
  await expect.poll(() => readScreen(dir(), "screen-1").states?.empty).toEqual({ overrides: [] });
  await expect(page.getByTestId("state-picker")).toHaveValue("empty");
  await expect(page.getByTestId("state-screen-1@empty")).toHaveAttribute("aria-selected", "true");
  await expect(page.getByTestId("screens-state-name")).toHaveCount(0);

  await page.getByTestId("screen-screen-1").click();
  await page.getByTestId("screens-add-state").click();
  await page.getByTestId("screens-state-submit").click();
  await expect.poll(() => Object.keys(readScreen(dir(), "screen-1").states ?? {}).sort()).toEqual(["empty", "state-1"]);
  await expect(page.getByTestId("state-picker")).toHaveValue("state-1");

  await page.getByTestId("screens-delete").click();
  await expect.poll(() => Object.keys(readScreen(dir(), "screen-1").states ?? {})).toEqual(["empty"]);
  await expect(page.getByTestId("screens-error")).toHaveCount(0);
});

test("rename_and_delete_screen_with_remove_anyway", async ({ page }) => {
  await openScreen(page, url(), "login");
  await page.getByTestId("screens-add-screen").click();
  await expect.poll(() => screenExists(dir(), "screen-1")).toBe(true);
  await page.getByTestId("screens-rename").click();
  await expect(page.getByTestId("screens-rename-input")).toHaveValue("screen-1");
  await enter(page, "screens-rename-input", "settings");
  await expect.poll(() => screenExists(dir(), "settings")).toBe(true);
  expect(screenExists(dir(), "screen-1")).toBe(false);
  await expect(page.getByTestId("screen-picker")).toHaveValue("settings");

  await page.getByTestId("screens-delete").click();
  await expect.poll(() => screenExists(dir(), "settings")).toBe(false);
  await expect(page.getByTestId("screens-error")).toHaveCount(0);

  const homeBefore = screenBytes(dir(), "home");
  const flowsBefore = flowsBytes(dir());
  await page.getByTestId("screen-home").click();
  await page.getByTestId("screens-delete").click();
  const alert = page.getByTestId("screens-error");
  await expect(alert).toBeVisible();
  await expect(alert).toHaveAttribute("role", "alert");
  await expect(alert).toContainText("still used by the tap link from login/submit");
  await expect(alert).toContainText("Remove anyway will remove this screen and also 1 link");
  await expect(alert).not.toContainText("cascade");
  expect(screenExists(dir(), "home")).toBe(true);
  await page.getByTestId("screens-add-screen").focus();
  await expect(alert).toBeVisible();

  await page.getByTestId("screens-remove-anyway").click();
  await expect.poll(() => screenExists(dir(), "home")).toBe(false);
  expect(readFlows(dir()).links).toEqual([]);
  await expect(page.getByTestId("screens-error")).toHaveCount(0);

  await page.keyboard.press("Control+z");
  await expect.poll(() => screenExists(dir(), "home")).toBe(true);
  expect(screenBytes(dir(), "home").equals(homeBefore)).toBe(true);
  expect(flowsBytes(dir()).equals(flowsBefore)).toBe(true);
});

test("state_mode_edit_writes_override", async ({ page }) => {
  const before = screenBytes(dir(), "login");
  const original = overridesOf(dir(), "login", "error");
  await openScreen(page, url(), "login", "error");
  await selectLayer(page, "title");
  await expect(page.getByTestId("properties-readonly")).toHaveCount(0);
  await expect(page.getByTestId("properties-state-note")).toContainText("@error");
  await enter(page, "input-opacity", "0.5");
  await expect.poll(() => overridesOf(dir(), "login", "error")).toEqual([...original, { target: "title", set: { opacity: 0.5 } }]);
  expect(baseNode(dir(), "login", "title").opacity).toBeUndefined();
  await shot(page, "task-6b-state-properties.png");

  await leaveField(page);
  await page.keyboard.press("Control+z");
  await expect.poll(() => screenBytes(dir(), "login").equals(before)).toBe(true);
  await expect(page.getByTestId("input-opacity")).toHaveValue("");
});

test("state_mode_reset_drops_the_override", async ({ page }) => {
  await openScreen(page, url(), "login", "error");
  await selectLayer(page, "title");
  const original = overridesOf(dir(), "login", "error");
  await enter(page, "input-opacity", "0.5");
  await expect.poll(() => overridesOf(dir(), "login", "error").length).toBe(original.length + 1);
  await page.getByTestId("reset-opacity").click();
  await expect.poll(() => overridesOf(dir(), "login", "error")).toEqual(original);
  expect(baseNode(dir(), "login", "title").opacity).toBeUndefined();
});

test("a_state_edit_of_a_value_the_base_sets_leaves_the_base_alone", async ({ page }) => {
  runCli(dir(), ["node", "set", "login/title", "opacity=0.8"]);
  await openScreen(page, url(), "login", "error");
  await selectLayer(page, "title");
  await expect(page.getByTestId("input-opacity")).toHaveValue("0.8");
  await enter(page, "input-opacity", "0.3");
  await expect.poll(() => overridesOf(dir(), "login", "error").at(-1)).toEqual({ target: "title", set: { opacity: 0.3 } });
  expect(baseNode(dir(), "login", "title").opacity).toBe(0.8);
  await page.getByTestId("reset-opacity").click();
  await expect.poll(() => overridesOf(dir(), "login", "error").some((entry) => entry.target === "title")).toBe(false);
  await expect(page.getByTestId("input-opacity")).toHaveValue("0.8");
});

test("a_node_the_state_added_can_be_selected_and_edited", async ({ page }) => {
  const added = runCli(dir(), [
    "state",
    "add-node",
    "login",
    "loading",
    JSON.stringify({ id: "skeleton", type: "rect", size: { w: "fill", h: 40 }, fill: "#CCCCCC" }),
    "--parent",
    "root",
  ]);
  expect(added.status, added.stderr).toBe(0);
  const original = overridesOf(dir(), "login", "loading");
  await openScreen(page, url(), "login", "loading");
  await selectLayer(page, "skeleton");
  await expect(page.getByTestId("properties-readonly")).toHaveCount(0);
  await enter(page, "input-opacity", "0.5");
  await expect.poll(() => overridesOf(dir(), "login", "loading")).toEqual([...original, { target: "skeleton", set: { opacity: 0.5 } }]);
  expect(readScreen(dir(), "login").root.children.some((child: { id: string }) => child.id === "skeleton")).toBe(false);
});

test("a_state_edit_survives_the_agent_changing_the_same_field_of_the_base", async ({ page }) => {
  const socket = await holdableSocket(page);
  await openScreen(page, url(), "login", "error");
  await selectLayer(page, "title");
  socket.hold();
  const agent = runCli(dir(), ["node", "set", "login/title", "opacity=0.3"]);
  expect(agent.status, agent.stderr).toBe(0);
  await enter(page, "input-opacity", "0.6");
  await expect.poll(() => overridesOf(dir(), "login", "error").at(-1)).toEqual({ target: "title", set: { opacity: 0.6 } });
  expect(baseNode(dir(), "login", "title").opacity).toBe(0.3);
  expect(overridesOf(dir(), "login", "error")[0].target).toBe("email");
  socket.release();
});

test("a_state_edit_while_the_agent_removes_the_state_is_refused_and_writes_nothing", async ({ page }) => {
  const socket = await holdableSocket(page);
  await openScreen(page, url(), "login", "error");
  await selectLayer(page, "title");
  socket.hold();
  const removed = runCli(dir(), ["state", "rm", "login", "error"]);
  expect(removed.status, removed.stderr).toBe(0);
  const after = screenBytes(dir(), "login");
  await enter(page, "input-opacity", "0.6");
  await expect(page.getByText("Changed by another writer. Your edit was not applied.").first()).toBeVisible();
  expect(screenBytes(dir(), "login").equals(after)).toBe(true);
  expect(readScreen(dir(), "login").states?.error).toBeUndefined();
  socket.release();
  await expect(page.getByTestId("screen-state-gone")).toBeVisible();
  await expect(page.getByTestId("screen-state-gone")).toContainText("@error");
  await expect(page.getByTestId("state-login@error")).toHaveCount(0);
  await expect(page.getByTestId("screen-login")).toHaveAttribute("aria-selected", "true");
  await expect(page.getByTestId("properties")).toHaveCount(0);
});

function shapeScreen(project: string): void {
  editScreen(project, "login", (file) => {
    const spacer = file.root.children.find((child: Json) => child.id === "spacer");
    spacer.fill = { type: "linear", angle: 90, stops: [{ at: 0, color: "#FF0000" }, { at: 1, color: "#0000FF" }] };
    spacer.effects = [{ type: "drop-shadow", x: 0, y: 2, blur: 4, spread: 0, color: "#00000040" }];
    spacer.radius = 4;
    spacer.layout = { mode: "column", padding: [8, 8, 8, 8] };
  });
}

test("a_list_element_edit_in_a_state_is_an_override_of_that_element_only", async ({ page }) => {
  shapeScreen(dir());
  await openScreen(page, url(), "login", "error");
  await selectLayer(page, "spacer");
  const original = overridesOf(dir(), "login", "error");
  await enter(page, "input-effects.0.blur", "12");
  await expect.poll(() => overridesOf(dir(), "login", "error").length).toBe(original.length + 1);
  expect(overridesOf(dir(), "login", "error").at(-1)).toEqual({ target: "spacer", set: { "effects.0.blur": 12 } });
  expect(baseNode(dir(), "login", "spacer").effects[0].blur).toBe(4);
});

test("fill_type_none_in_a_state_overrides_with_no_fill_and_reset_brings_the_base_back", async ({ page }) => {
  shapeScreen(dir());
  await openScreen(page, url(), "login", "error");
  await selectLayer(page, "spacer");
  const original = overridesOf(dir(), "login", "error");
  await page.getByTestId("select-fill.kind").selectOption("none");
  await expect.poll(() => overridesOf(dir(), "login", "error").at(-1)).toEqual({ target: "spacer", set: { fill: null } });
  await expect(page.getByTestId("select-fill.kind")).toHaveValue("none");
  expect(baseNode(dir(), "login", "spacer").fill.type).toBe("linear");

  await page.getByTestId("reset-fill.kind").click();
  await expect.poll(() => overridesOf(dir(), "login", "error")).toEqual(original);
  await expect(page.getByTestId("select-fill.kind")).toHaveValue("linear");

  await page.getByTestId("select-fill.kind").selectOption("solid");
  await expect.poll(() => overridesOf(dir(), "login", "error").length).toBe(original.length + 1);
  await page.getByTestId("select-fill.kind").selectOption("none");
  await expect.poll(() => overridesOf(dir(), "login", "error").at(-1)).toEqual({ target: "spacer", set: { fill: null } });
  await expect(page.getByTestId("select-fill.kind")).toHaveValue("none");
  expect(overridesOf(dir(), "login", "error").length).toBe(original.length + 1);
});

const RESETS: { name: string; node: string; field: string; key: string; value: unknown; shown: string }[] = [
  { name: "scalar", node: "title", field: "opacity", key: "opacity", value: 0.5, shown: "" },
  { name: "fill angle", node: "spacer", field: "fill.angle", key: "fill.angle", value: 45, shown: "90" },
  { name: "shadow part", node: "spacer", field: "effects.0.blur", key: "effects.0.blur", value: 12, shown: "4" },
  { name: "radius", node: "spacer", field: "radius", key: "radius", value: 12, shown: "4" },
];

for (const entry of RESETS) {
  test(`reset_of_an_overridden_${entry.name.replace(/ /g, "_")}_drops_the_override`, async ({ page }) => {
    shapeScreen(dir());
    editScreen(dir(), "login", (file) => {
      file.states.error.overrides.push({ target: entry.node, set: { [entry.key]: entry.value } });
    });
    const baseBefore = readScreen(dir(), "login").root;
    await openScreen(page, url(), "login", "error");
    await selectLayer(page, entry.node);
    await expect(page.getByTestId(`overridden-${entry.field}`)).toHaveAccessibleName("Overridden in this state");
    await page.getByTestId(`reset-${entry.field}`).click();
    await expect
      .poll(() => JSON.stringify(overridesOf(dir(), "login", "error")).includes(entry.key.replace(/\.\d+\.|\.\d+$/, "")))
      .toBe(false);
    expect(JSON.stringify(overridesOf(dir(), "login", "error"))).not.toContain("null");
    expect(readScreen(dir(), "login").root).toEqual(baseBefore);
    await expect(page.getByTestId(`input-${entry.field}`)).toHaveValue(entry.shown);
    await expect(page.getByTestId(`reset-${entry.field}`)).toHaveCount(0);
    await expect(page.getByTestId(`overridden-${entry.field}`)).toHaveCount(0);
  });
}

async function padding(page: Page): Promise<string[]> {
  return Promise.all([0, 1, 2, 3].map((side) => page.getByTestId(`input-layout.padding.${side}`).inputValue()));
}

async function undoRedo(page: Page, project: string, before: Buffer, after: Buffer): Promise<void> {
  await leaveField(page);
  await page.keyboard.press("Control+z");
  await expect.poll(() => screenBytes(project, "login").equals(before)).toBe(true);
  await page.keyboard.press("Control+Shift+z");
  await expect.poll(() => screenBytes(project, "login").equals(after)).toBe(true);
}

test("reset_of_one_padding_side_keeps_the_other_sides_the_editor_wrote", async ({ page }) => {
  shapeScreen(dir());
  await openScreen(page, url(), "login", "error");
  await selectLayer(page, "spacer");
  await expect(page.getByTestId("padding-link")).toHaveAttribute("aria-pressed", "true");
  await enter(page, "input-layout.padding.0", "20");
  await expect.poll(() => JSON.stringify(overridesOf(dir(), "login", "error").at(-1))).toContain("layout.padding");
  expect(overridesOf(dir(), "login", "error").at(-1)).toEqual({ target: "spacer", set: { "layout.padding": [20, 20, 20, 20] } });
  await page.getByTestId("padding-link").click();
  await enter(page, "input-layout.padding.2", "30");
  await expect.poll(() => overridesOf(dir(), "login", "error").at(-1)).toEqual({ target: "spacer", set: { "layout.padding": [20, 20, 20, 20], "layout.padding.2": 30 } });
  expect(overridesOf(dir(), "login", "error").length).toBe(2);
  await expect.poll(() => padding(page)).toEqual(["20", "20", "30", "20"]);
  const before = screenBytes(dir(), "login");
  await page.getByTestId("reset-layout.padding.1").click();
  await expect.poll(() => JSON.stringify(overridesOf(dir(), "login", "error"))).toContain("[20,8,20,20]");
  expect(overridesOf(dir(), "login", "error").slice(1)).toEqual([
    { target: "spacer", set: { "layout.padding": [20, 8, 20, 20], "layout.padding.2": 30 } },
  ]);
  await expect.poll(() => padding(page)).toEqual(["20", "8", "30", "20"]);
  await expect(page.getByTestId("reset-layout.padding.1")).toHaveCount(0);
  await expect(page.getByTestId("overridden-layout.padding.1")).toHaveCount(0);
  await expect(page.getByTestId("overridden-layout.padding.0")).toBeVisible();
  await expect(page.locator('[role="alert"]')).toHaveCount(0);
  expect(baseNode(dir(), "login", "spacer").layout.padding).toEqual([8, 8, 8, 8]);
  const after = screenBytes(dir(), "login");
  await undoRedo(page, dir(), before, after);
});

test("reset_of_a_side_after_padding_was_set_and_set_back_leaves_the_other_sides_alone", async ({ page }) => {
  shapeScreen(dir());
  const original = overridesOf(dir(), "login", "error").length;
  editScreen(dir(), "login", (file) => {
    file.states.error.overrides.push({ target: "spacer", set: { "layout.padding": [20, 20, 20, 20] } }, { target: "spacer", set: { "layout.padding": [8, 8, 8, 8] } });
  });
  expect(runCli(dir(), ["state", "add", "login", "formatted"]).status).toBe(0);
  await openScreen(page, url(), "login", "error");
  await selectLayer(page, "spacer");
  await expect.poll(() => padding(page)).toEqual(["8", "8", "8", "8"]);
  const before = screenBytes(dir(), "login");
  await page.getByTestId("reset-layout.padding.0").click();
  await expect.poll(() => JSON.stringify(overridesOf(dir(), "login", "error"))).toContain("[8,20,20,20]");
  expect(overridesOf(dir(), "login", "error").slice(original)).toEqual([
    { target: "spacer", set: { "layout.padding": [8, 20, 20, 20] } },
    { target: "spacer", set: { "layout.padding": [8, 8, 8, 8] } },
  ]);
  await expect(page.getByTestId("reset-layout.padding.0")).toHaveCount(0);
  expect(await padding(page)).toEqual(["8", "8", "8", "8"]);
  await expect(page.locator('[role="alert"]')).toHaveCount(0);
  const after = screenBytes(dir(), "login");
  await undoRedo(page, dir(), before, after);
});

test("reset_of_a_side_after_the_state_replaced_the_card_around_the_node_leaves_the_other_sides_alone", async ({ page }) => {
  shapeScreen(dir());
  editScreen(dir(), "login", (file) => {
    const at = file.root.children.findIndex((child: Json) => child.id === "spacer");
    const spacer = file.root.children[at];
    file.root.children[at] = { id: "card", type: "frame", children: [spacer] };
    const replacement = { ...spacer, layout: { mode: "column", padding: [20, 20, 20, 20] } };
    file.states.error.overrides.push({ op: "replace", target: "card", node: { id: "card", type: "frame", children: [replacement] } });
  });
  await openScreen(page, url(), "login", "error");
  await selectLayer(page, "spacer");
  const original = overridesOf(dir(), "login", "error").length;
  await expect.poll(() => padding(page)).toEqual(["20", "20", "20", "20"]);
  await enter(page, "input-layout.padding.0", "8");
  await expect.poll(() => overridesOf(dir(), "login", "error").length).toBe(original + 1);
  await expect.poll(() => padding(page)).toEqual(["8", "8", "8", "8"]);
  await page.getByTestId("padding-link").click();
  await enter(page, "input-layout.padding.0", "3");
  await expect
    .poll(() => overridesOf(dir(), "login", "error").slice(original))
    .toEqual([{ target: "spacer", set: { "layout.padding": [8, 8, 8, 8], "layout.padding.0": 3 } }]);
  await expect.poll(() => padding(page)).toEqual(["3", "8", "8", "8"]);
  const before = screenBytes(dir(), "login");
  await page.getByTestId("reset-layout.padding.0").click();
  await expect.poll(() => overridesOf(dir(), "login", "error").slice(original)).toEqual([{ target: "spacer", set: { "layout.padding": [8, 8, 8, 8] } }]);
  await expect.poll(() => padding(page)).toEqual(["8", "8", "8", "8"]);
  await expect(page.locator('[role="alert"]')).toHaveCount(0);
  const after = screenBytes(dir(), "login");
  await undoRedo(page, dir(), before, after);
});

test("reset_of_one_radius_corner_keeps_the_other_corners_the_editor_wrote", async ({ page }) => {
  shapeScreen(dir());
  await openScreen(page, url(), "login", "error");
  await selectLayer(page, "spacer");
  await page.getByTestId("radius-corners").click();
  await enter(page, "input-radius.0", "20");
  await expect.poll(() => JSON.stringify(overridesOf(dir(), "login", "error").at(-1))).toContain("radius");
  await enter(page, "input-radius.2", "30");
  await expect.poll(() => JSON.stringify(overridesOf(dir(), "login", "error"))).toContain("30");
  const corners = () => Promise.all([0, 1, 2, 3].map((corner) => page.getByTestId(`input-radius.${corner}`).inputValue()));
  await expect.poll(() => corners()).toEqual(["20", "4", "30", "4"]);
  const before = screenBytes(dir(), "login");
  await page.getByTestId("reset-radius.0").click();
  await expect.poll(async () => (await corners())[0]).toBe("4");
  await expect.poll(() => corners()).toEqual(["4", "4", "30", "4"]);
  expect(JSON.stringify(overridesOf(dir(), "login", "error"))).toContain("30");
  await expect(page.locator('[role="alert"]')).toHaveCount(0);
  await expect(page.getByTestId("reset-radius.0")).toHaveCount(0);
  expect(baseNode(dir(), "login", "spacer").radius).toBe(4);
  const after = screenBytes(dir(), "login");
  await undoRedo(page, dir(), before, after);
});

test("reset_of_a_stop_colour_inside_a_whole_fill_keeps_the_fill_valid", async ({ page }) => {
  shapeScreen(dir());
  await openScreen(page, url(), "login", "error");
  await selectLayer(page, "spacer");
  await page.getByTestId("select-fill.kind").selectOption("radial");
  await expect.poll(() => JSON.stringify(overridesOf(dir(), "login", "error"))).toContain("radial");
  await enter(page, "input-fill.stops.0.color", "#00FF00");
  await expect.poll(() => JSON.stringify(overridesOf(dir(), "login", "error"))).toContain("00FF00");
  const before = screenBytes(dir(), "login");
  await page.getByTestId("reset-fill.stops.0.color").click();
  await expect.poll(() => JSON.stringify(overridesOf(dir(), "login", "error"))).not.toContain("00FF00");
  await expect(page.locator('[role="alert"]')).toHaveCount(0);
  const kept = overridesOf(dir(), "login", "error").filter((entry: Json) => entry.target === "spacer");
  expect(JSON.stringify(kept)).toContain("radial");
  expect(JSON.stringify(kept)).toContain("#FF0000");
  await expect(page.getByTestId("select-fill.kind")).toHaveValue("radial");
  await expect(page.getByTestId("overridden-fill.stops.0.color")).toHaveCount(0);
  await expect(page.getByTestId("reset-fill.stops.0.color")).toHaveCount(0);
  const after = screenBytes(dir(), "login");
  await undoRedo(page, dir(), before, after);
});

test("reset_of_a_shadow_blur_inside_a_whole_effects_list_keeps_the_added_effect", async ({ page }) => {
  shapeScreen(dir());
  await openScreen(page, url(), "login", "error");
  await selectLayer(page, "spacer");
  await enter(page, "input-effects.0.blur", "11");
  await expect.poll(() => JSON.stringify(overridesOf(dir(), "login", "error"))).toContain("11");
  await page.getByTestId("add-effect").selectOption("drop-shadow");
  await expect(page.getByTestId("input-effects.1.blur")).toBeVisible();
  await expect.poll(() => JSON.stringify(overridesOf(dir(), "login", "error"))).toContain('"effects":[');
  await expect(page.getByTestId("reset-effects.1.blur")).toHaveCount(0);
  await expect(page.getByTestId("overridden-effects.1.blur")).toHaveAttribute("title", /Reset the whole effects/);
  const before = screenBytes(dir(), "login");
  await page.getByTestId("reset-effects.0.blur").click();
  await expect(page.getByTestId("input-effects.0.blur")).toHaveValue("4");
  await expect(page.locator('[role="alert"]')).toHaveCount(0);
  await expect(page.getByTestId("input-effects.1.blur")).toBeVisible();
  const text = JSON.stringify(overridesOf(dir(), "login", "error").filter((entry: Json) => entry.target === "spacer"));
  expect(text).not.toContain("11");
  expect(baseNode(dir(), "login", "spacer").effects).toHaveLength(1);
  const after = screenBytes(dir(), "login");
  await undoRedo(page, dir(), before, after);
});

test("the_whole_effects_reset_drops_the_state_override_and_undoes_byte_for_byte", async ({ page }) => {
  shapeScreen(dir());
  await openScreen(page, url(), "login", "error");
  await selectLayer(page, "spacer");
  await expect(page.getByTestId("reset-effects")).toHaveCount(0);
  await page.getByTestId("add-effect").selectOption("drop-shadow");
  await expect(page.getByTestId("input-effects.1.blur")).toBeVisible();
  await expect(page.getByTestId("reset-effects.1.blur")).toHaveCount(0);
  await expect(page.getByTestId("reset-effects")).toBeVisible();
  const before = screenBytes(dir(), "login");
  await page.getByTestId("reset-effects").click();
  await expect.poll(() => JSON.stringify(overridesOf(dir(), "login", "error").filter((entry: Json) => entry.target === "spacer"))).not.toContain("effects");
  await expect(page.getByTestId("input-effects.1.blur")).toHaveCount(0);
  await expect(page.getByTestId("reset-effects")).toHaveCount(0);
  await expect(page.locator('[role="alert"]')).toHaveCount(0);
  expect(baseNode(dir(), "login", "spacer").effects).toHaveLength(1);
  const after = screenBytes(dir(), "login");
  await undoRedo(page, dir(), before, after);
});

for (const field of ["layout.padding.1", "effects.0.blur"]) {
  test(`a_refused_reset_of_${field.replace(/\./g, "_")}_is_told_plainly_under_the_field_and_in_the_status_line`, async ({ page }) => {
    shapeScreen(dir());
    editScreen(dir(), "login", (file) => {
      file.states.error.overrides.push({ target: "spacer", set: { "layout.padding": [20, 21, 22, 23], "effects.0.blur": 12 } });
    });
    await openScreen(page, url(), "login", "error");
    await selectLayer(page, "spacer");
    await expect(page.getByTestId("padding-link")).toHaveAttribute("aria-pressed", "false");
    const before = screenBytes(dir(), "login");
    let refused = false;
    await page.route("**/api/ops", async (route) => {
      if (refused) return route.continue();
      refused = true;
      await route.fulfill({
        status: 400,
        contentType: "application/json",
        body: JSON.stringify({ error: { code: "INVALID_VALUE", message: "raw server sentence", hint: "raw server hint" } }),
      });
    });
    const plain = "This field could not be reset in @error. Nothing was changed.";
    await page.getByTestId(`reset-${field}`).click();
    const alert = page.getByTestId("properties").locator('[role="alert"]');
    await expect(alert).toHaveCount(1);
    await expect(alert).toContainText(plain);
    await expect(alert).not.toContainText("raw server");
    await expect(page.getByTestId("status-error")).toContainText(plain);
    await expect(page.getByTestId("status-error")).not.toContainText("raw server");
    expect(refused).toBe(true);
    expect(screenBytes(dir(), "login").equals(before)).toBe(true);
    await page.getByTestId(`reset-${field}`).click();
    await expect.poll(() => screenBytes(dir(), "login").equals(before)).toBe(false);
    await expect(page.getByTestId(`reset-${field}`)).toHaveCount(0);
  });
}

test("a_state_that_does_not_exist_opens_on_the_base_screen_with_a_plain_message", async ({ page }) => {
  await page.goto(`${url()}#/screen/login@ghost?node=title`);
  await expect(page.getByTestId("screen-state-gone")).toBeVisible();
  await expect(page.getByTestId("screen-state-gone")).toContainText("This screen has no state called @ghost; the base screen is shown.");
  await expect(page.getByTestId("screen-state-gone")).not.toContainText("removed");
  await expect(page.getByTestId("screen-state-gone")).not.toContainText("Your edit was not applied");
  await expect(page.getByTestId("canvas-error")).toHaveCount(0);
  await expect(page.getByTestId("screen-login")).toHaveAttribute("aria-selected", "true");
});

test("undoing_ones_own_add_state_says_the_state_was_removed_not_that_an_edit_failed", async ({ page }) => {
  await openScreen(page, url(), "login");
  await page.getByTestId("screens-add-state").click();
  await page.getByTestId("screens-state-name").fill("temp");
  await page.getByTestId("screens-state-name").press("Enter");
  await expect(page.getByTestId("state-picker")).toHaveValue("temp");
  await leaveField(page);
  await page.keyboard.press("Control+z");
  await expect(page.getByTestId("screen-state-gone")).toBeVisible();
  await expect(page.getByTestId("screen-state-gone")).toContainText("@temp was removed");
  await expect(page.getByTestId("screen-state-gone")).not.toContainText("Your edit was not applied");
});

test("text_style_reset_in_a_state_drops_the_override_and_is_not_offered_when_inherited", async ({ page }) => {
  editScreen(dir(), "login", (file) => {
    file.states.error.overrides.push({ target: "title", set: { style: "{type.body}" } });
  });
  await openScreen(page, url(), "login", "error");
  await selectLayer(page, "title");
  await expect(page.getByTestId("overridden-style")).toBeVisible();
  await page.getByTestId("reset-style").click();
  await expect.poll(() => JSON.stringify(overridesOf(dir(), "login", "error")).includes("style")).toBe(false);
  expect(JSON.stringify(overridesOf(dir(), "login", "error"))).not.toContain("null");
  await expect(page.getByTestId("reset-style")).toHaveCount(0);
});

test("a_field_the_state_does_not_override_offers_no_reset", async ({ page }) => {
  shapeScreen(dir());
  await openScreen(page, url(), "login", "error");
  await selectLayer(page, "spacer");
  await expect(page.getByTestId("input-effects.0.blur")).toHaveValue("4");
  await expect(page.getByTestId("reset-effects.0.blur")).toHaveCount(0);
  await expect(page.getByTestId("reset-radius")).toHaveCount(0);
  await expect(page.getByTestId("reset-fill.angle")).toHaveCount(0);
  await expect(page.locator(".state-mark")).toHaveCount(0);
  await enter(page, "input-radius", "9");
  await expect(page.getByTestId("overridden-radius")).toBeVisible();
});

test("a_field_set_to_the_same_value_as_the_base_still_counts_as_overridden", async ({ page }) => {
  shapeScreen(dir());
  editScreen(dir(), "login", (file) => {
    file.states.error.overrides.push({ target: "spacer", set: { radius: 4 } });
  });
  await openScreen(page, url(), "login", "error");
  await selectLayer(page, "spacer");
  await expect(page.getByTestId("overridden-radius")).toBeVisible();
  await expect(page.getByTestId("reset-radius")).toBeVisible();
});

test("picking_not_set_on_a_select_the_state_does_not_override_leaves_the_select_on_the_base_value", async ({ page }) => {
  const set = runCli(dir(), ["node", "set", "login/title", "role=heading"]);
  expect(set.status, set.stderr).toBe(0);
  await openScreen(page, url(), "login", "error");
  await selectLayer(page, "title");
  const before = screenBytes(dir(), "login");
  await expect(page.getByTestId("select-role")).toHaveValue("heading");
  await page.getByTestId("select-role").selectOption("");
  await expect(page.getByTestId("select-role")).toHaveValue("heading", { timeout: 800 });
  await page.waitForTimeout(2500);
  await expect(page.getByTestId("select-role")).toHaveValue("heading");
  expect(screenBytes(dir(), "login").equals(before)).toBe(true);
  expect(baseNode(dir(), "login", "title").role).toBe("heading");
});

test("an_agent_state_override_on_the_selected_node_updates_the_field", async ({ page }) => {
  await openScreen(page, url(), "login", "error");
  await selectLayer(page, "title");
  await expect(page.getByTestId("input-opacity")).toHaveValue("");
  const result = runCli(dir(), ["state", "override", "login", "error", "title", "opacity=0.3"]);
  expect(result.status, result.stderr).toBe(0);
  await expect(page.getByTestId("input-opacity")).toHaveValue("0.3");
});

test("screen_properties_write_device_mode_notes_and_status_bar", async ({ page }) => {
  await openScreen(page, url(), "login");
  await expect(page.getByTestId("inspector-screen")).toBeVisible();
  await expect(page.getByTestId("screen-device")).toHaveValue("pixel-8");
  await expect(page.getByTestId("screen-device").locator("option", { hasText: "custom" })).toHaveCount(1);
  await expect(page.getByTestId("screen-device").locator("option", { hasText: "custom" })).toContainText("acme-tablet");
  await expect(page.getByTestId("screen-device").locator("option[value=iphone-15]")).toHaveCount(1);
  await expect(page.getByTestId("screen-device-facts")).toContainText("android");

  await page.getByTestId("screen-device").selectOption("iphone-15");
  await expect.poll(() => readScreen(dir(), "login").device).toBe("iphone-15");
  await expect(page.getByTestId("screen-device-facts")).toContainText("ios");

  await page.getByTestId("screen-mode").selectOption("dark");
  await expect.poll(() => readScreen(dir(), "login").mode).toBe("dark");

  await page.getByTestId("screen-notes").fill("Shown after logout only");
  await leaveField(page);
  await expect.poll(() => readScreen(dir(), "login").notes).toBe("Shown after logout only");

  await page.getByTestId("screen-status-bar").selectOption("dark-content");
  await expect.poll(() => readScreen(dir(), "login").statusBar).toBe("dark-content");

  await page.getByTestId("screen-status-bar-per-mode").check();
  await expect.poll(() => readScreen(dir(), "login").statusBar).toEqual({ light: "dark-content", dark: "dark-content" });
  await page.getByTestId("screen-status-bar-dark").selectOption("light-content");
  await expect.poll(() => readScreen(dir(), "login").statusBar).toEqual({ light: "dark-content", dark: "light-content" });
  await shot(page, "task-6b-screen-properties.png");

  await page.getByTestId("screen-status-bar-per-mode").uncheck();
  await expect.poll(() => readScreen(dir(), "login").statusBar).toBe("dark-content");
  await page.getByTestId("screen-mode").selectOption("");
  await expect.poll(() => readScreen(dir(), "login").mode).toBeUndefined();
});

test("a_states_status_bar_is_written_with_the_state_and_keeps_the_rest", async ({ page }) => {
  const socket = await holdableSocket(page);
  await openScreen(page, url(), "login", "error");
  await expect(page.getByTestId("screen-device")).toHaveCount(0);
  await expect(page.getByTestId("screen-state-note")).toContainText("@error");
  const before = readScreen(dir(), "login");
  await page.getByTestId("screen-status-bar").selectOption("light-content");
  await expect.poll(() => readScreen(dir(), "login").states.error.statusBar).toBe("light-content");
  const after = readScreen(dir(), "login");
  expect(after.states.error.overrides).toEqual(before.states.error.overrides);
  expect(after.states.loading).toEqual(before.states.loading);
  expect(after.root).toEqual(before.root);
  expect(after.statusBar).toBeUndefined();

  socket.hold();
  const edited = runCli(dir(), ["node", "set", "login/title", "text=Edited by an agent"]);
  expect(edited.status, edited.stderr).toBe(0);
  await page.getByTestId("screen-status-bar-per-mode").check();
  await expect.poll(() => readScreen(dir(), "login").states.error.statusBar).toEqual({ light: "light-content", dark: "light-content" });
  expect(baseNode(dir(), "login", "title").text).toBe("Edited by an agent");
});

test("start_here_writes_flows_start", async ({ page }) => {
  await openScreen(page, url(), "login");
  await expect(page.getByTestId("screen-login").getByTestId("start-tag")).toBeVisible();
  await page.getByTestId("screen-home").click();
  await page.getByTestId("screens-start").click();
  await expect.poll(() => readFlows(dir()).start).toBe("home");
  await expect(page.getByTestId("screen-home").getByTestId("start-tag")).toBeVisible();
  await expect(page.getByTestId("screen-login").getByTestId("start-tag")).toHaveCount(0);
  await page.getByTestId("state-login@error").click();
  await page.getByTestId("screens-start").click();
  await expect.poll(() => readFlows(dir()).start).toBe("login@error");
});

test("interaction_form_links_flow", async ({ page }) => {
  await openScreen(page, url(), "login");
  await selectLayer(page, "title");
  await expect(page.getByTestId("props-interaction")).toBeVisible();
  await page.getByTestId("interaction-action").selectOption("navigate");
  await page.getByTestId("interaction-to").selectOption("home");
  await page.getByTestId("interaction-transition").selectOption("slide");
  await page.getByTestId("interaction-duration").fill("300");
  await page.getByTestId("interaction-apply").click();
  await expect
    .poll(() => readFlows(dir()).links.find((link: Record<string, unknown>) => link.from === "login/title"))
    .toEqual({ from: "login/title", on: "tap", action: "navigate", to: "home", transition: { type: "slide", duration: 300 } });
  await expect(page.getByTestId("interaction-link-tap")).toContainText("navigate home");
  await shot(page, "task-6b-interaction.png");

  await page.getByTestId("interaction-to").selectOption("login");
  await page.getByTestId("interaction-apply").click();
  await expect
    .poll(() => readFlows(dir()).links.find((link: Record<string, unknown>) => link.from === "login/title")?.to)
    .toBe("login");
  expect(readFlows(dir()).links.find((link: Record<string, unknown>) => link.from === "login/title")?.transition).toEqual({ type: "slide", duration: 300 });

  await page.goto(`${url()}#/flows`);
  await expect(page.getByTestId("flow-arrow-0")).toBeVisible();
  await expect(page.getByTestId("flow-arrow-1")).toBeVisible();

  await page.goto(`${url()}#/screen/login`);
  await selectLayer(page, "title");
  await page.getByTestId("interaction-remove").click();
  await expect.poll(() => readFlows(dir()).links.some((link: Record<string, unknown>) => link.from === "login/title")).toBe(false);
  await expect(page.getByTestId("interaction-link-tap")).toHaveCount(0);
});

test("interaction_form_shows_a_real_server_refusal_where_the_person_acted", async ({ page }) => {
  const socket = await holdableSocket(page);
  await openScreen(page, url(), "login");
  await selectLayer(page, "title");
  await page.getByTestId("interaction-action").selectOption("navigate");
  await page.getByTestId("interaction-to").selectOption("home");
  socket.hold();
  const removed = runCli(dir(), ["screen", "rm", "home", "--cascade"]);
  expect(removed.status, removed.stderr).toBe(0);
  const flowsBefore = flowsBytes(dir());
  await page.getByTestId("interaction-apply").click();
  const alert = page.getByTestId("interaction-error");
  await expect(alert).toBeVisible();
  await expect(alert).toHaveAttribute("role", "alert");
  await expect(alert).toContainText("home");
  expect(flowsBytes(dir()).equals(flowsBefore)).toBe(true);
  expect(readFlows(dir()).links.some((link: Json) => link.from === "login/title")).toBe(false);
  expect(screenExists(dir(), "home")).toBe(false);
});

test("interaction_form_explains_a_missing_target_and_links_a_state", async ({ page }) => {
  await openScreen(page, url(), "login");
  await selectLayer(page, "title");
  await page.getByTestId("interaction-apply").click();
  await expect(page.getByTestId("interaction-error")).toContainText("Choose the screen to go to");
  await page.getByTestId("interaction-action").selectOption("set-state");
  await expect(page.getByTestId("interaction-error")).toHaveCount(0);
  await page.getByTestId("interaction-state").selectOption("loading");
  await page.getByTestId("interaction-apply").click();
  await expect
    .poll(() => readFlows(dir()).links.find((link: Record<string, unknown>) => link.from === "login/title"))
    .toEqual({ from: "login/title", on: "tap", action: "set-state", state: "loading" });
});

test("keyboard_only_add_a_state_and_set_a_field_in_it", async ({ page }) => {
  await openScreen(page, url(), "login");
  await page.getByTestId("screens-add-state").focus();
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("screens-state-name")).toBeFocused();
  await page.keyboard.type("offline");
  await page.keyboard.press("Enter");
  await expect.poll(() => readScreen(dir(), "login").states.offline).toEqual({ overrides: [] });
  await expect(page.getByTestId("state-picker")).toHaveValue("offline");

  await page.getByRole("tree", { name: "Layers" }).focus();
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await expect(page.getByTestId("inspector-id")).toHaveText("title");
  await page.getByTestId("input-opacity").focus();
  await page.keyboard.type("0.4");
  await page.keyboard.press("Enter");
  await expect.poll(() => overridesOf(dir(), "login", "offline")).toEqual([{ target: "title", set: { opacity: 0.4 } }]);
  expect(baseNode(dir(), "login", "title").opacity).toBeUndefined();
});
