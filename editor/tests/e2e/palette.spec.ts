import { expect, test, type Page } from "@playwright/test";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { MAPPED_COMMANDS, TERMINAL_WRITES, type CliCommand } from "../../src/palette/commands";
import { chooseCommand, fillForm, openPalette, runCommand, sameDesign } from "./support/palette";
import { cleanup, copyFixture, runCli, startServer, type RunningServer } from "./support/server";

let server: RunningServer | null = null;
let project: string | null = null;
let twin: string | null = null;

test.beforeEach(async () => {
  project = copyFixture("basic");
  server = await startServer(project);
});

test.afterEach(() => {
  cleanup(server, project);
  if (twin) cleanup(null, twin);
  server = null;
  project = null;
  twin = null;
});

const file = (name: string) => path.join(project!, "design", name);
const text = (name: string) => readFileSync(file(name), "utf8");
const screen = (id: string) => JSON.parse(text(`screens/${id}.json`));
const nodeOf = (id: string): Record<string, any> => {
  const find = (node: any): any => (node.id === id ? node : (node.children ?? []).map(find).find(Boolean));
  return find(screen("login").root);
};

async function open(page: Page, hash = "#/screen/login"): Promise<void> {
  await page.goto(`${server!.url}${hash}`);
  await expect(page.getByTestId("canvas-image")).toBeVisible();
  await expect(page.getByTestId("live-indicator")).toContainText("live");
}

async function shot(page: Page, name: string): Promise<void> {
  const dir = process.env.PROTODACTYL_SHOT_DIR;
  if (dir) await page.screenshot({ path: path.join(dir, name) });
}

function twinCopy(): string {
  twin = copyFixture("basic");
  return twin;
}

const ids = async (page: Page) => page.getByTestId("palette-item").evaluateAll((items) => items.map((item) => (item as HTMLElement).dataset.id));

const commandsLoaded = (page: Page) => expect(page.locator('[data-testid="palette-item"][data-id^="cli:"]')).not.toHaveCount(0);

test("palette_finds_cli_and_editor_commands", async ({ page }) => {
  await open(page);
  await page.getByTestId("palette").click();
  await expect(page.getByTestId("palette-input")).toBeFocused();
  await commandsLoaded(page);
  await shot(page, "task-7a-palette.png");
  await page.getByTestId("palette-input").fill("undo");
  expect(await ids(page)).toEqual(expect.arrayContaining(["cli:undo"]));
  await page.getByTestId("palette-input").fill("tok set");
  expect((await ids(page))[0]).toBe("cli:token set");
  await page.getByTestId("palette-input").fill("flows");
  expect(await ids(page)).toContain("action:open-flows");
  await page.getByTestId("palette-input").fill("go login");
  expect((await ids(page))[0]).toBe("action:go:screen:login");
  await page.getByTestId("palette-input").fill("compare");
  expect((await ids(page))[0]).toBe("cli:compare");
  expect(await ids(page)).not.toContain("action:open-compare");
  await page.getByTestId("palette-input").fill("activity");
  expect(await ids(page)).toContain("cli:history");
  expect(await ids(page)).not.toContain("action:open-activity");
});

test("palette_node_set_form_sends_op", async ({ page }) => {
  await open(page);
  await chooseCommand(page, "node set");
  await fillForm(page, { node: "login/title", pairs: "text=From the palette\nfill={color.primary}" });
  await page.getByTestId("palette-field-pairs").press("Control+Enter");
  await expect(page.getByTestId("palette-dialog")).toHaveCount(0);
  await expect.poll(() => nodeOf("title").text).toBe("From the palette");
  expect(nodeOf("title").fill).toBe("{color.primary}");
  await expect(page.getByTestId("last-activity")).toContainText("you: node set login/title");
  await expect(page.getByTestId("status-error")).toHaveCount(0);
});

test("palette_compare_shows_command_line", async ({ page }) => {
  await open(page);
  await chooseCommand(page, "compare");
  await expect(page.getByTestId("palette-command-line")).toHaveText("protodactyl compare");
  await fillForm(page, { screen: "login", target: "web", format: "html" });
  await expect(page.getByTestId("palette-command-line")).toHaveText("protodactyl compare login --target web --format html");
  await expect(page.getByTestId("palette-submit")).toHaveCount(0);
  const before = text("screens/login.json");
  await page.getByTestId("palette-copy").click();
  await expect(page.getByTestId("palette-copy")).toHaveText(/Copied|Copy/);
  expect(text("screens/login.json")).toBe(before);
});

test("palette_forms_leave_the_files_the_cli_leaves", async ({ page }) => {
  await open(page);
  const other = twinCopy();
  const same = () => sameDesign(project!, other);

  await runCommand(page, "node set", { node: "login/title", pairs: "text=Sign in\nfill={color.primary}\nopacity=0.5" });
  runCli(other, ["node", "set", "login/title", "text=Sign in", "fill={color.primary}", "opacity=0.5"]);
  await expect.poll(() => nodeOf("title").opacity).toBe(0.5);
  expect(same()).toEqual({ equal: true, differing: [] });

  await runCommand(page, "token set", { path: "color.primary", value: "#112233", mode: "dark" });
  runCli(other, ["token", "set", "color.primary", "#112233", "--mode", "dark"]);
  await expect.poll(() => text("tokens.json")).toContain("#112233");
  expect(same()).toEqual({ equal: true, differing: [] });

  await runCommand(page, "state add", { screen: "login", state: "empty" });
  runCli(other, ["state", "add", "login", "empty"]);
  await expect.poll(() => text("screens/login.json")).toContain('"empty"');
  expect(same()).toEqual({ equal: true, differing: [] });

  const ops = [
    { op: "node.set", screen: "login", id: "title", set: { text: "Two ops" } },
    { op: "annotation.add", screen: "login", target: "title", text: "from a file" },
  ];
  const dir = mkdtempSync(path.join(tmpdir(), "protodactyl-ops-"));
  const opsFile = path.join(dir, "ops.json");
  writeFileSync(opsFile, JSON.stringify(ops, null, 2));
  await runCommand(page, "apply", { source: JSON.stringify(ops, null, 2) });
  runCli(other, ["apply", opsFile]);
  await expect.poll(() => nodeOf("title").text).toBe("Two ops");
  expect(same()).toEqual({ equal: true, differing: [] });

  await runCommand(page, "node mv", { node: "login/spacer", parent: "root", index: "0" });
  runCli(other, ["node", "mv", "login/spacer", "--parent", "root", "--index", "0"]);
  await expect.poll(() => screen("login").root.children[0].id).toBe("spacer");
  expect(same()).toEqual({ equal: true, differing: [] });

  const device = { id: "pocket", width: 360, height: 780, density: 3, platform: "android", safeArea: [24, 0, 24, 0] };
  const deviceFile = path.join(dir, "device.json");
  writeFileSync(deviceFile, JSON.stringify(device));
  await runCommand(page, "device add", { source: JSON.stringify(device) });
  runCli(other, ["device", "add", deviceFile]);
  await expect.poll(() => text("protodactyl.json")).toContain("pocket");
  expect(same()).toEqual({ equal: true, differing: [] });

  await runCommand(page, "state override", { screen: "login", state: "empty", node: "title", pairs: "text=Nothing here" });
  runCli(other, ["state", "override", "login", "empty", "title", "text=Nothing here"]);
  await expect.poll(() => text("screens/login.json")).toContain("Nothing here");
  expect(same()).toEqual({ equal: true, differing: [] });
});

test("palette_covers_every_writing_command_the_live_server_lists", async ({ page }) => {
  await open(page);
  const listed = await page.evaluate(async () => (await fetch("/api/commands", { credentials: "same-origin" })).json());
  const commands = listed as CliCommand[];
  const writers = commands.filter((command) => command.writes).map((command) => command.name);
  expect(writers.length).toBeGreaterThan(30);
  const uncovered = writers.filter((name) => !(MAPPED_COMMANDS.includes(name) || name in TERMINAL_WRITES || name === "undo" || name === "redo"));
  expect(uncovered).toEqual([]);
  await openPalette(page);
  await commandsLoaded(page);
  const offered = new Set(await ids(page));
  expect(commands.filter((command) => !offered.has(`cli:${command.name}`)).map((command) => command.name)).toEqual([]);
  await page.getByTestId("palette-input").fill("scaffold web");
  expect((await ids(page))[0]).toBe("cli:scaffold web");
});

test("palette_undo_undoes_the_last_gesture", async ({ page }) => {
  await open(page);
  const original = readFileSync(file("screens/login.json"));
  await runCommand(page, "node set", { node: "login/title", pairs: "text=Changed" });
  await expect.poll(() => nodeOf("title").text).toBe("Changed");
  await openPalette(page, "undo");
  await expect(page.getByTestId("palette-item").first()).toHaveAttribute("data-id", "cli:undo");
  await page.keyboard.press("Enter");
  await expect.poll(() => readFileSync(file("screens/login.json")).equals(original)).toBe(true);
  await openPalette(page, "redo");
  await page.keyboard.press("Enter");
  await expect.poll(() => nodeOf("title").text).toBe("Changed");
});

test("palette_history_opens_the_activity_list", async ({ page }) => {
  await open(page);
  await openPalette(page, "history");
  await expect(page.getByTestId("palette-item").first()).toHaveAttribute("data-id", "cli:history");
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("activity-list")).toBeVisible();
});

test("palette_keyboard_only", async ({ page }) => {
  await open(page);
  await page.getByTestId("layer-title").click();
  await expect(page.getByTestId("inspector-id")).toHaveText("title");
  await page.keyboard.press("Control+k");
  await expect(page.getByTestId("palette-input")).toBeFocused();
  await page.keyboard.type("state");
  const first = await ids(page);
  await page.keyboard.press("ArrowDown");
  await expect(page.locator('[data-testid="palette-item"][aria-selected="true"]')).toHaveAttribute("data-id", first[1]!);
  await page.keyboard.press("ArrowUp");
  await expect(page.locator('[data-testid="palette-item"][aria-selected="true"]')).toHaveAttribute("data-id", first[0]!);
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("palette-dialog")).toHaveCount(0);
  await expect(page.getByTestId("inspector-id")).toHaveText("title");
  await page.keyboard.press("Control+k");
  await page.keyboard.type("annotation add");
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("palette-field-node")).toBeFocused();
  await page.keyboard.type("login/title");
  await page.keyboard.press("Tab");
  await page.keyboard.type("keyboard note");
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("palette-dialog")).toHaveCount(0);
  await expect.poll(() => text("screens/login.json")).toContain("keyboard note");
});

test("palette_form_keeps_the_server_refusal_and_what_was_typed", async ({ page }) => {
  await open(page);
  await chooseCommand(page, "node set");
  await fillForm(page, { node: "login/nope", pairs: "text=Hello" });
  await page.getByTestId("palette-field-pairs").press("Control+Enter");
  const alert = page.getByTestId("palette-error-node");
  await expect(alert).toBeVisible();
  await expect(alert).toHaveAttribute("role", "alert");
  await expect(page.getByTestId("palette-field-node")).toHaveValue("login/nope");
  await expect(page.getByTestId("palette-field-pairs")).toHaveValue("text=Hello");
  await shot(page, "task-7a-form-error.png");
  await page.getByTestId("palette-field-node").fill("login/title");
  await page.getByTestId("palette-field-pairs").press("Control+Enter");
  await expect(page.getByTestId("palette-dialog")).toHaveCount(0);
  await expect.poll(() => nodeOf("title").text).toBe("Hello");
});

test("palette_inline_required_message", async ({ page }) => {
  await open(page);
  await chooseCommand(page, "node set");
  await page.getByTestId("palette-field-node").fill("login/title");
  await page.getByTestId("palette-field-node").press("Enter");
  await expect(page.getByTestId("palette-error-pairs")).toContainText("required");
  expect(nodeOf("title").text).toBe("Welcome back");
});

test("problems_count_follows_an_agent_write_and_choosing_one_selects_its_node", async ({ page }) => {
  await open(page);
  const toggle = page.getByTestId("problems-toggle");
  await expect(toggle).toHaveText("no problems");
  expect(runCli(project!, ["node", "set", "login/title", "fill=#FFFFFF"]).status).toBe(0);
  await expect(toggle).toHaveText("1 warning");
  await expect(toggle).toHaveAttribute("data-warnings", "1");
  await toggle.click();
  const row = page.getByTestId("problem-row");
  await expect(row).toHaveCount(1);
  await expect(row).toContainText("raw color #FFFFFF equals a color token");
  await shot(page, "task-7a-problems.png");
  await page.getByTestId("layer-spacer").click();
  await expect(page.getByTestId("inspector-id")).toHaveText("spacer");
  await row.click();
  await expect(page.getByTestId("inspector-id")).toHaveText("title");
  await expect(page.getByTestId("problems-list")).toHaveCount(0);
  expect(runCli(project!, ["node", "set", "login/title", "fill={color.on-surface}"]).status).toBe(0);
  await expect(toggle).toHaveText("no problems");
});

test("an_error_in_the_status_line_is_still_there_after_an_agents_write", async ({ page }) => {
  await open(page);
  await chooseCommand(page, "node set");
  await fillForm(page, { node: "login/nope", pairs: "text=Hello" });
  await page.getByTestId("palette-field-pairs").press("Control+Enter");
  await expect(page.getByTestId("status-error")).toContainText("couldn't apply");
  await page.keyboard.press("Escape");
  expect(runCli(project!, ["node", "set", "login/title", "text=Agent wrote this"]).status).toBe(0);
  await expect(page.getByTestId("last-activity")).toContainText("agent edited");
  await expect(page.getByTestId("status-error")).toContainText("couldn't apply");
  await page.getByTestId("status-error-dismiss").click();
  await expect(page.getByTestId("status-error")).toHaveCount(0);
  await expect(page.getByTestId("last-activity")).toContainText("agent edited");
});

test("palette_writes_a_value_with_spaces_the_way_the_cli_does", async ({ page }) => {
  await open(page);
  const other = twinCopy();
  await runCommand(page, "node set", { node: "login/title", pairs: "text= padded \nname=  two  " });
  runCli(other, ["node", "set", "login/title", "text= padded ", "name=  two  "]);
  await expect.poll(() => nodeOf("title").text).toBe(" padded ");
  expect(nodeOf("title").name).toBe("  two  ");
  expect(sameDesign(project!, other)).toEqual({ equal: true, differing: [] });
});

test("palette_keeps_the_keyboard_after_a_refusal_made_with_the_mouse", async ({ page }) => {
  await open(page);
  await runCommand(page, "node set", { node: "login/title", pairs: "text=Changed" });
  await expect.poll(() => nodeOf("title").text).toBe("Changed");
  await page.getByTestId("layer-spacer").click();
  await page.getByRole("button", { name: "Flows" }).focus();
  await page.evaluate(() => document.activeElement?.setAttribute("data-return-probe", "1"));
  expect(await page.evaluate(() => document.activeElement?.tagName)).toBe("BUTTON");
  const posts: string[] = [];
  page.on("request", (request) => {
    if (request.method() !== "GET") posts.push(request.url());
  });
  await chooseCommand(page, "node set");
  await fillForm(page, { node: "login/nope", pairs: "text=Hello" });
  await page.getByTestId("palette-submit").click();
  await expect(page.getByTestId("palette-error-node")).toBeVisible();
  await expect(page.getByTestId("palette-submit")).toBeEnabled();
  const inside = () => page.evaluate(() => Boolean(document.activeElement?.closest('[role="dialog"]')));
  expect(await inside()).toBe(true);
  const file = readFileSync(path.join(project!, "design", "screens", "login.json"));
  const sent = posts.length;
  await page.keyboard.press("Delete");
  await page.keyboard.press("v");
  await page.keyboard.press("Control+z");
  await page.waitForTimeout(400);
  expect(posts.length).toBe(sent);
  expect(readFileSync(path.join(project!, "design", "screens", "login.json")).equals(file)).toBe(true);
  expect(await inside()).toBe(true);
  await expect(page.getByTestId("palette-form")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("palette-dialog")).toHaveCount(0);
  expect(await page.evaluate(() => document.activeElement?.getAttribute("data-return-probe"))).toBe("1");
});

test("palette_double_submit_posts_once_and_shows_no_error", async ({ page }) => {
  await open(page);
  await chooseCommand(page, "node dup");
  await fillForm(page, { node: "login/title", new_id: "tdup" });
  await page.getByTestId("palette-form").evaluate((form) => {
    (form as HTMLFormElement).requestSubmit();
    (form as HTMLFormElement).requestSubmit();
  });
  await expect(page.getByTestId("palette-dialog")).toHaveCount(0);
  await expect.poll(() => nodeOf("tdup")?.id).toBe("tdup");
  await page.waitForTimeout(500);
  await expect(page.getByTestId("status-error")).toHaveCount(0);
  expect(text("screens/login.json").split('"tdup"').length - 1).toBe(1);
});

test("palette_finds_commands_by_plain_words", async ({ page }) => {
  await open(page);
  for (const [words, first] of [
    ["delete node", "cli:node rm"],
    ["remove node", "cli:node rm"],
    ["new screen", "cli:screen add"],
    ["duplicate", "cli:node dup"],
    ["node.set", "cli:node set"],
    ["revert", "cli:undo"],
    ["problems", "cli:validate"],
  ]) {
    await openPalette(page, words);
    expect((await ids(page))[0], words).toBe(first);
    await page.keyboard.press("Escape");
  }
});

test("the_problems_list_closes_on_escape_and_returns_focus_to_its_button", async ({ page }) => {
  await open(page);
  expect(runCli(project!, ["node", "set", "login/title", "fill=#FFFFFF"]).status).toBe(0);
  const toggle = page.getByTestId("problems-toggle");
  await expect(toggle).toHaveText("1 warning");
  await toggle.click();
  await expect(page.getByTestId("problems-list")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("problems-list")).toHaveCount(0);
  await expect(toggle).toBeFocused();
});

test("palette_writes_a_padded_name_the_way_the_cli_does", async ({ page }) => {
  await open(page);
  const other = twinCopy();
  await runCommand(page, "screen add", { id: "padx", name: "  X  " });
  runCli(other, ["screen", "add", "padx", "--name", "  X  "]);
  await expect.poll(() => screen("padx").name).toBe("  X  ");
  expect(sameDesign(project!, other)).toEqual({ equal: true, differing: [] });
});
