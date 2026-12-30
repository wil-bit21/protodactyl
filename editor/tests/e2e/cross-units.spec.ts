import { expect, test, type Page } from "@playwright/test";
import { readFileSync, writeFileSync } from "node:fs";
import { at, boxOf, bytesOf, centre, childIds, cli, dragBetween, nodeIn, openLogin, parentIdOf, pick, seedShapes, shot, watchPosts, type Post } from "./support/manipulate";
import { openPalette, runCommand } from "./support/palette";
import { cleanup, copyFixture, runCli, startServer, type RunningServer } from "./support/server";
import { overridesOf } from "./support/states";
import { componentFile, readJson } from "./support/tokens";

let server: RunningServer | null = null;
let project: string | null = null;

test.beforeEach(async () => {
  project = copyFixture("basic");
  seedShapes(project);
  server = await startServer(project);
});

test.afterEach(() => {
  cleanup(server, project);
});

const NOT_HERE = "not available here";
const errorOverrides = () => overridesOf(project!, "login", "error");

async function openError(page: Page): Promise<void> {
  await openLogin(page, server!.url);
  await page.getByTestId("state-login@error").click();
  await expect(page.getByTestId("state-picker")).toHaveValue("error");
}

async function drawIn(page: Page, tool: string, id = "canvas-box"): Promise<void> {
  const frame = await boxOf(page, id);
  await page.keyboard.press(tool);
  await dragBetween(page, at(frame, 0.5, 0.3), at(frame, 0.7, 0.6));
}

async function onePost(posts: Post[]): Promise<void> {
  await expect.poll(() => posts.length).toBeGreaterThan(0);
  await expect.poll(() => posts.every((post) => post.status !== null)).toBe(true);
  expect(posts.map((post) => post.url)).toEqual(["ops"]);
}

async function runAction(page: Page, query: string, id: string): Promise<void> {
  await openPalette(page, query);
  await expect(page.getByTestId("palette-item").first()).toHaveAttribute("data-id", `action:${id}`);
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("palette-dialog")).toHaveCount(0);
}

test("state_mode_draw_writes_add", async ({ page }) => {
  await openError(page);
  const before = errorOverrides().length;
  const root = JSON.stringify(nodeIn(project!, "root"));
  const posts = watchPosts(page);
  await drawIn(page, "r");
  await expect.poll(() => errorOverrides().length).toBe(before + 1);
  expect(errorOverrides().at(-1)).toMatchObject({ op: "add", target: "canvas-box", node: { id: "rect-1", type: "rect" } });
  expect(JSON.stringify(nodeIn(project!, "root"))).toBe(root);
  await expect(page.getByTestId("inspector-id")).toHaveText("rect-1");
  await onePost(posts);
  await expect(page.getByTestId("input-size.w")).toBeVisible();
  await shot(page, "task-7b-draw-in-state.png");

  await drawIn(page, "r");
  await expect.poll(() => errorOverrides().at(-1)?.node?.id).toBe("rect-2");
  await page.keyboard.press("Control+z");
  await page.keyboard.press("Control+z");
  await expect.poll(() => errorOverrides().length).toBe(before);
});

test("text, icon and image are added to the state", async ({ page }) => {
  await openError(page);
  const frame = await boxOf(page, "canvas-box");
  await page.keyboard.press("t");
  await page.mouse.click(at(frame, 0.5, 0.5).x, at(frame, 0.5, 0.5).y);
  await page.keyboard.type("Wrong password");
  await page.keyboard.press("Enter");
  await expect.poll(() => errorOverrides().at(-1)).toMatchObject({ op: "add", node: { id: "text-1", text: "Wrong password" } });

  await pick(page, "canvas-box");
  await page.getByTestId("insert-button").click();
  await page.getByTestId("insert-image").click();
  await expect.poll(() => errorOverrides().at(-1)).toMatchObject({ op: "add", node: { id: "image-1" } });
  await pick(page, "canvas-box");
  await page.getByTestId("insert-button").click();
  await page.getByTestId("insert-icon").click();
  await page.getByTestId("icon-option").first().click();
  await expect.poll(() => errorOverrides().at(-1)).toMatchObject({ op: "add", node: { id: "icon-1" } });
  expect(nodeIn(project!, "text-1")).toBeNull();
});

test("state_mode_delete_writes_remove", async ({ page }) => {
  await openError(page);
  await pick(page, "dot");
  await page.keyboard.press("Delete");
  await expect.poll(() => errorOverrides().at(-1)).toEqual({ op: "remove", target: "dot" });
  await expect(page.getByTestId("layer-dot")).toHaveCount(0);
  expect(nodeIn(project!, "dot")).not.toBeNull();
});

test("a layer that only the state has is drawn into, edited, nudged and deleted", async ({ page }) => {
  cli(project!, ["state", "add-node", "login", "error", "--parent", "canvas-box", '{"id":"note","type":"text","text":"Old words","position":{"x":120,"y":20}}']);
  await openError(page);
  const note = await boxOf(page, "note");
  await page.mouse.dblclick(centre(note).x, centre(note).y);
  await page.keyboard.press("Control+a");
  await page.keyboard.type("New words");
  await page.keyboard.press("Enter");
  await expect.poll(() => JSON.stringify(errorOverrides())).toContain("New words");
  const edited = await boxOf(page, "note");
  await page.mouse.click(centre(edited).x, centre(edited).y);
  await expect(page.getByTestId("inspector-id")).toHaveText("note");
  await page.keyboard.press("ArrowRight");
  await expect.poll(() => JSON.stringify(errorOverrides())).toContain('"position.x":121');
  await page.keyboard.press("Delete");
  await expect(page.getByTestId("layer-note")).toHaveCount(0);
  const shown = runCli(project!, ["inspect", "login@error", "--json"]);
  expect(shown.status, shown.stderr).toBe(0);
  expect(shown.stdout).not.toContain("New words");
});

test("a layer the base hides is listed in a state and can be shown there", async ({ page }) => {
  cli(project!, ["node", "add", "login", "--parent", "root", "--type", "text", "--id", "err", "--set", "text=Wrong password", "--set", "visible=false"]);
  await openError(page);
  await expect(page.getByTestId("layer-err")).toHaveClass(/layer-hidden/);
  await page.getByTestId("layer-eye-err").click();
  await expect(page.getByTestId("layer-err")).not.toHaveClass(/layer-hidden/);
  expect(errorOverrides()).toContainEqual({ target: "err", set: { visible: true } });
  expect(nodeIn(project!, "err")!.visible).toBe(false);
  await boxOf(page, "err");
});

test("the eye hides a layer in a state and brings it back", async ({ page }) => {
  await openError(page);
  const before = bytesOf(project!);
  await page.getByTestId("layer-eye-dot").click();
  await expect(page.getByTestId("layer-dot")).toHaveClass(/layer-hidden/);
  await expect.poll(errorOverrides).toContainEqual({ target: "dot", set: { visible: false } });
  await page.getByTestId("layer-eye-dot").click();
  await expect(page.getByTestId("layer-dot")).not.toHaveClass(/layer-hidden/);
  await expect.poll(() => bytesOf(project!).equals(before)).toBe(true);
});

test("nudges and a resize in a state write the file the CLI writes for the same edits", async ({ page }) => {
  const other = copyFixture("basic");
  try {
    seedShapes(other);
    await openError(page);
    const before = errorOverrides();
    const dot = await boxOf(page, "dot");
    await page.mouse.click(centre(dot).x, centre(dot).y);
    for (let x = 21; x <= 24; x += 1) {
      await page.keyboard.press("ArrowRight");
      await expect.poll(() => errorOverrides().at(-1)?.set?.["position.x"]).toBe(x);
      cli(other, ["state", "override", "login", "error", "dot", `position.x=${x}`]);
    }
    await page.getByTestId("input-size.w").fill("60");
    await page.keyboard.press("Enter");
    await expect.poll(() => errorOverrides().at(-1)?.set?.["size.w"]).toBe(60);
    cli(other, ["state", "override", "login", "error", "dot", "size.w=60"]);
    expect(errorOverrides()).toEqual([...before, { target: "dot", set: { "position.x": 24, "size.w": 60 } }]);
    expect(bytesOf(project!).equals(bytesOf(other))).toBe(true);
  } finally {
    cleanup(null, other);
  }
});

test("an id cannot be changed in a state, a name can", async ({ page }) => {
  await openError(page);
  const before = bytesOf(project!);
  await page.getByTestId("layer-submit").dblclick({ modifiers: ["Alt"] });
  await expect(page.getByTestId("layers-alert")).toContainText("base screen");
  await expect(page.getByTestId("layer-id-input")).toHaveCount(0);
  expect(bytesOf(project!).equals(before)).toBe(true);
  await page.getByTestId("layer-submit").dblclick();
  await page.getByTestId("layer-name-input").fill("Send");
  await page.keyboard.press("Enter");
  await expect.poll(errorOverrides).toContainEqual({ target: "submit", set: { name: "Send" } });
});

test("state_mode_move_refused", async ({ page }) => {
  await openError(page);
  const before = bytesOf(project!);
  const dot = await boxOf(page, "dot");
  await dragBetween(page, centre(dot), { x: centre(dot).x + 60, y: centre(dot).y + 20 });
  await expect(page.getByTestId("canvas-alert")).toContainText(NOT_HERE);
  await pick(page, "dot");
  await page.keyboard.press("Control+d");
  await expect(page.locator('[data-testid="canvas-alert"], [data-testid="layers-alert"]').first()).toContainText(NOT_HERE);
  expect(bytesOf(project!).equals(before)).toBe(true);
});

test("one resize in a state is one entry, and undo gives the bytes back beside an agent's write", async ({ page }) => {
  await openError(page);
  await pick(page, "dot");
  const before = bytesOf(project!);
  const posts = watchPosts(page);
  const handle = (await page.getByTestId("handle-se").boundingBox())!;
  await dragBetween(page, centre(handle), { x: centre(handle).x + 30, y: centre(handle).y + 20 });
  await expect.poll(() => errorOverrides().at(-1)?.target).toBe("dot");
  await onePost(posts);
  const resized = bytesOf(project!);
  await page.keyboard.press("Control+z");
  await expect.poll(() => bytesOf(project!).equals(before)).toBe(true);
  await page.keyboard.press("Control+Shift+z");
  await expect.poll(() => bytesOf(project!).equals(resized)).toBe(true);

  cli(project!, ["state", "override", "login", "error", "title", "text=Agent words"]);
  await pick(page, "title");
  await expect(page.getByTestId("input-text")).toHaveValue("Agent words");
  const dot = await boxOf(page, "dot");
  await page.mouse.click(centre(dot).x, centre(dot).y);
  await expect(page.getByTestId("inspector-id")).toHaveText("dot");
  await page.keyboard.press("ArrowRight");
  await expect.poll(() => JSON.stringify(errorOverrides().filter((entry) => entry.target === "dot"))).toContain('"position.x":21');
  expect(JSON.stringify(errorOverrides())).toContain("Agent words");
});

test("open_component_from_instance_child", async ({ page }) => {
  await openLogin(page, server!.url);
  await pick(page, "submit.label");
  await page.getByTestId("inspector-open-component").click();
  await expect(page.getByTestId("component-title")).toHaveText("button");
  await expect(page.getByTestId("variant-cell-0")).toBeVisible();
  await expect(page.getByTestId("tool-rect")).toHaveCount(0);
  await page.keyboard.press("r");
  await page.keyboard.press("Control+z");
  await expect(page.getByTestId("component-title")).toHaveText("button");
  await page.getByTestId("screen-login").click();
  await expect(page.getByTestId("canvas-image")).toBeVisible();
  await expect(page.getByTestId("tool-select")).toHaveAttribute("aria-pressed", "true");
});

test("choosing a screen while the tokens are open shows that screen", async ({ page }) => {
  await openLogin(page, server!.url);
  await page.getByTestId("left-tab-tokens").click();
  await openPalette(page, "go to token color.primary");
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/#\/tokens/);
  await page.getByTestId("screen-home").click();
  await expect(page).toHaveURL(/#\/screen\/home/);
  await expect(page.getByTestId("canvas-image")).toBeVisible();
});

test("new_component_then_place_with_i", async ({ page }) => {
  await openLogin(page, server!.url);
  await page.getByTestId("left-tab-components").click();
  await page.getByTestId("component-new").click();
  await expect(page.getByTestId("component-title")).toHaveText("new-component");
  await page.getByTestId("component-back").click();
  await expect(page.getByTestId("canvas-image")).toBeVisible();
  const frame = await boxOf(page, "canvas-box");
  await page.keyboard.press("i");
  await page.getByTestId("component-option-new-component").click();
  await page.mouse.click(at(frame, 0.6, 0.4).x, at(frame, 0.6, 0.4).y);
  await expect.poll(() => nodeIn(project!, "new-component-1")).toMatchObject({ type: "instance", component: "new-component" });
  expect(parentIdOf(project!, "new-component-1")).toBe("canvas-box");
});

test("a component card inserts its component on the screen", async ({ page }) => {
  await openLogin(page, server!.url);
  const frame = await boxOf(page, "canvas-box");
  await page.getByTestId("left-tab-components").click();
  await page.getByTestId("component-insert-button").click();
  await expect(page.getByTestId("tool-instance")).toHaveAttribute("aria-pressed", "true");
  await page.mouse.click(at(frame, 0.5, 0.5).x, at(frame, 0.5, 0.5).y);
  await expect.poll(() => nodeIn(project!, "button-1")).toMatchObject({ type: "instance", component: "button" });
  await expect(page.getByTestId("tool-select")).toHaveAttribute("aria-pressed", "true");
});

test("palette_reaches_tools_tokens_components_frame", async ({ page }) => {
  await openLogin(page, server!.url);
  await openPalette(page, "tool");
  await expect(page.locator('[data-testid="palette-item"][data-id^="action:tool:"]')).toHaveCount(6);
  await shot(page, "task-7b-palette-tools.png");
  await page.keyboard.press("Escape");
  await runAction(page, "draw a rectangle", "tool:rect");
  await expect(page.getByTestId("tool-rect")).toHaveAttribute("aria-pressed", "true");
  await expect(page.getByTestId("frame-toggle")).toHaveAttribute("aria-pressed", "true");
  await runAction(page, "toggle device frame", "toggle-device-frame");
  await expect(page.getByTestId("frame-toggle")).toHaveAttribute("aria-pressed", "false");
  await runAction(page, "go to token color.primary", "go:token:color.primary");
  await expect(page).toHaveURL(/#\/tokens\/color\.primary/);
  await openPalette(page, "go to");
  await shot(page, "task-7b-palette-go-to.png");
  await page.keyboard.press("Escape");
  await runAction(page, "go to component text-field", "go:component:text-field");
  await expect(page.getByTestId("component-title")).toHaveText("text-field");
  await openPalette(page, "");
  await expect(page.getByTestId("palette-dialog")).not.toContainText("later version");
});

test("the palette reorders, re-parents, renames an id and places an instance with the keyboard", async ({ page }) => {
  await openLogin(page, server!.url);
  await runCommand(page, "node mv", { node: "login/c", parent: "list", index: "0" });
  await expect.poll(() => childIds(project!, "list")).toEqual(["c", "a", "b"]);
  await runCommand(page, "node mv", { node: "login/a", parent: "canvas-box" });
  await expect.poll(() => parentIdOf(project!, "a")).toBe("canvas-box");
  await runCommand(page, "node set", { node: "login/b", pairs: "id=second" });
  await expect.poll(() => childIds(project!, "list")).toEqual(["c", "second"]);
  await runCommand(page, "node add", { screen: "login", parent: "list", type: "instance", id: "again", set: "component=button" });
  await expect.poll(() => nodeIn(project!, "again")).toMatchObject({ type: "instance", component: "button" });
});

test("instance_component_swap", async ({ page }) => {
  await openLogin(page, server!.url);
  await pick(page, "password");
  const posts = watchPosts(page);
  await page.getByTestId("select-component").selectOption("button");
  await expect.poll(() => nodeIn(project!, "password")).toMatchObject({ component: "button", props: { label: "Password" } });
  expect(nodeIn(project!, "password")?.variant ?? {}).toEqual({});
  await expect(page.getByTestId("select-variant.kind")).toBeVisible();
  await onePost(posts);
  await page.keyboard.press("Control+z");
  await expect.poll(() => nodeIn(project!, "password")?.component).toBe("text-field");

  const before = bytesOf(project!);
  await pick(page, "submit");
  await page.getByTestId("select-component").selectOption("text-field");
  await expect(page.getByTestId("props-component").locator('[role="alert"]')).toContainText("loading");
  expect(bytesOf(project!).equals(before)).toBe(true);
});

test("slot_on_component_base", async ({ page }) => {
  await page.goto(`${server!.url}#/component/button`);
  const cell = page.getByTestId("variant-cell-0");
  await expect(cell).toBeVisible();
  await expect(page.getByTestId("input-slot")).toHaveCount(0);
  await page.waitForTimeout(600);
  const box = (await cell.boundingBox())!;
  const zoom = Number(await page.getByTestId("component-canvas-stage").getAttribute("data-zoom"));
  await page.mouse.click(box.x + 30 * zoom, box.y + 22 * zoom);
  await expect(page.getByTestId("component-node-id")).toHaveText("label");
  await page.getByTestId("input-slot").fill("leading");
  await page.getByTestId("input-slot").press("Enter");
  await expect.poll(() => JSON.stringify(readJson(componentFile(project!, "button")).base)).toContain('"slot":"leading"');
  await page.getByTestId("input-slot").blur();
  await page.keyboard.press("Control+z");
  await expect.poll(() => JSON.stringify(readJson(componentFile(project!, "button")).base)).not.toContain('"slot"');
});

const write = (id: string, file: Record<string, unknown>) => writeFileSync(componentFile(project!, id), `${JSON.stringify({ schema: "protodactyl/1", id, ...file }, null, 2)}\n`);

test("a component file whose prop has no default is named in the message, and the editor stays usable", async ({ page }) => {
  await openLogin(page, server!.url);
  write("strict", {
    props: { label: { type: "text" } },
    base: { id: "strict", type: "frame", children: [{ id: "words", type: "text", text: "{props.label}" }] },
  });
  await expect(page.getByTestId("status-error")).toContainText("components/strict.json");
  await expect(page.getByTestId("status-error")).toContainText("default");
  await expect(page.getByTestId("canvas-image")).toBeVisible();
  await pick(page, "title");
  await expect(page.getByTestId("inspector-id")).toHaveText("title");
});

test("a component with 50 variants shows them all, and undo works in the component view", async ({ page }) => {
  write("many", {
    variants: { tone: Array.from({ length: 50 }, (_, index) => `t${index}`) },
    base: { id: "many", type: "frame", size: { w: 40, h: 20 }, fill: "#2563EB" },
    variantRules: Array.from({ length: 49 }, (_, index) => ({ when: { tone: `t${index + 1}` }, target: "many", set: { "size.w": 41 + index } })),
  });
  write("strict", {
    props: { label: { type: "text", default: "Words" } },
    base: { id: "strict", type: "frame", layout: { mode: "row", padding: 8 }, children: [{ id: "words", type: "text", text: "{props.label}" }] },
  });
  await page.goto(`${server!.url}#/component/many`);
  await expect(page.locator('[data-testid^="variant-cell-"]')).toHaveCount(50);
  await expect(page.getByTestId("status-error")).toHaveCount(0);
  await page.goto(`${server!.url}#/component/strict`);
  await expect(page.getByTestId("component-title")).toHaveText("strict");
  await expect(page.getByTestId("variant-cell-0")).toBeVisible();
  await expect(page.getByTestId("status-error")).toHaveCount(0);

  await page.getByTestId("variant-cell-0").focus();
  const before = readFileSync(componentFile(project!, "strict"));
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("input-opacity")).toBeVisible();
  await page.getByTestId("input-opacity").fill("0.5");
  await page.getByTestId("input-opacity").press("Enter");
  await expect.poll(() => readJson(componentFile(project!, "strict")).base.opacity).toBe(0.5);
  await page.getByTestId("input-opacity").blur();
  await page.keyboard.press("Control+z");
  await expect.poll(() => readJson(componentFile(project!, "strict")).base.opacity).toBeUndefined();
  expect(readJson(componentFile(project!, "strict"))).toEqual(JSON.parse(before.toString("utf8")));
  await expect(page.getByTestId("component-title")).toHaveText("strict");
});

test("an agent's inspect reads the same after a Reset wrote the default as when the field was never there", () => {
  const inspected = (reset: boolean) => {
    const file = {
      schema: "protodactyl/1",
      id: "probe",
      base: {
        id: "probe",
        type: "frame",
        layout: { mode: "none" },
        size: { w: 120, h: 80 },
        stroke: { color: "#111111", width: 1, ...(reset ? { align: "inside", dash: [] } : {}) },
        scroll: { axis: "y", ...(reset ? { x: 0, y: 0 } : {}) },
        ...(reset ? { effects: [], safeArea: [] } : {}),
        children: [
          {
            id: "photo",
            type: "rect",
            size: { w: 40, h: 40 },
            fill: { type: "placeholder", seed: "one", ...(reset ? { style: "photo" } : {}) },
            position: { x: 4, y: 4, ...(reset ? { absolute: false } : {}) },
            ...(reset ? { compare: { ignore: false } } : {}),
          },
        ],
      },
    };
    writeFileSync(componentFile(project!, "probe"), `${JSON.stringify(file, null, 2)}\n`);
    const out = runCli(project!, ["inspect", "login", "--json"]);
    expect(out.status, out.stderr || out.stdout).toBe(0);
    expect(out.stdout).toContain("probe-1.photo");
    return JSON.parse(out.stdout).data;
  };
  writeFileSync(componentFile(project!, "probe"), `${JSON.stringify({ schema: "protodactyl/1", id: "probe", base: { id: "probe", type: "frame" } })}\n`);
  cli(project!, ["node", "add", "login", "--parent", "canvas-box", "--type", "instance", "--id", "probe-1", "--set", "component=probe"]);
  expect(inspected(true)).toEqual(inspected(false));
});

test("Space drags the component grid while a cell has the keyboard focus", async ({ page }) => {
  await page.goto(`${server!.url}#/component/button`);
  await expect(page.getByTestId("variant-cell-0")).toBeVisible();
  await page.waitForTimeout(600);
  await page.getByTestId("variant-cell-0").focus();
  const before = (await page.getByTestId("variant-cell-0").boundingBox())!;
  await page.mouse.move(before.x + 10, before.y + 10);
  await page.keyboard.down("Space");
  await page.mouse.down();
  await page.mouse.move(before.x + 70, before.y + 40, { steps: 3 });
  await page.mouse.up();
  await page.keyboard.up("Space");
  const after = (await page.getByTestId("variant-cell-0").boundingBox())!;
  expect(Math.round(after.x - before.x)).toBe(60);
  expect(Math.round(after.y - before.y)).toBe(30);
});
