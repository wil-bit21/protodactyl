import { expect, test, type Page } from "@playwright/test";
import { readFileSync } from "node:fs";
import path from "node:path";
import { cleanup, copyFixture, runCli, startServer, type RunningServer } from "./support/server";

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

const loginFile = () => path.join(project!, "design", "screens", "login.json");
const bytes = () => readFileSync(loginFile());
const text = () => readFileSync(loginFile(), "utf8");

async function open(page: Page): Promise<void> {
  await page.goto(`${server!.url}#/screen/login`);
  await expect(page.getByTestId("canvas-image")).toBeVisible();
  await page.getByTestId("layer-title").click();
  await expect(page.getByTestId("inspector-id")).toHaveText("title");
}

async function addNote(page: Page, note: string, count: number): Promise<void> {
  await page.getByTestId("annotation-input").fill(note);
  await page.getByTestId("annotation-add").click();
  await expect(page.getByTestId("annotation")).toHaveCount(count);
  await expect(page.getByTestId("annotation-error")).toHaveCount(0);
}

async function refusalOutlivesAgent(page: Page, message: string, value: string): Promise<void> {
  const edit = runCli(project!, ["node", "set", "home/greeting", `text=${value}`]);
  expect(edit.status, edit.stderr).toBe(0);
  await expect(page.getByTestId("last-activity")).toContainText("agent edited home/greeting");
  await expect(page.getByTestId("status-error")).toContainText(message);
}

async function shot(page: Page, name: string): Promise<void> {
  const dir = process.env.PROTODACTYL_SHOT_DIR;
  if (dir) await page.screenshot({ path: path.join(dir, name) });
}

test("undo_restores_file_bytes", async ({ page }) => {
  const original = bytes();
  await open(page);
  await addNote(page, "check the contrast", 1);
  await expect.poll(() => text()).toContain("check the contrast");
  const edited = bytes();
  expect(edited.equals(original)).toBe(false);

  await page.keyboard.press("Control+z");
  await expect.poll(() => bytes().equals(original)).toBe(true);
  await expect(page.getByTestId("annotation")).toHaveCount(0);
  await expect(page.getByTestId("last-activity")).toContainText("Undo: add note on title");
  await shot(page, "task-3b-status-after-undo.png");

  await page.keyboard.press("Control+Shift+z");
  await expect.poll(() => bytes().equals(edited)).toBe(true);
  await expect(page.getByTestId("annotation")).toHaveCount(1);
  await expect(page.getByTestId("last-activity")).toContainText("Redo: add note on title");

  await page.keyboard.press("Control+z");
  await expect.poll(() => bytes().equals(original)).toBe(true);
  await page.keyboard.press("Control+y");
  await expect.poll(() => bytes().equals(edited)).toBe(true);
});

test("a key pressed in a text field is left to the field", async ({ page }) => {
  await open(page);
  await addNote(page, "note-one", 1);
  await expect.poll(() => text()).toContain("note-one");
  await page.getByTestId("annotation-input").fill("note-two");
  await page.getByTestId("annotation-add").click();
  await expect(page.getByTestId("annotation")).toHaveCount(2);
  await expect.poll(() => text()).toContain("note-two");

  await page.getByTestId("annotation-input").fill("draft");
  await page.getByTestId("annotation-input").press("Control+z");
  await page.locator("body").click({ position: { x: 5, y: 5 } });
  await page.keyboard.press("Control+z");
  await expect.poll(() => text()).not.toContain("note-two");
  expect(text()).toContain("note-one");
  await expect(page.getByTestId("annotation")).toHaveCount(1);
});

test("an empty text field does not swallow the key", async ({ page }) => {
  await open(page);
  await addNote(page, "note-one", 1);
  await expect.poll(() => text()).toContain("note-one");
  await page.getByTestId("annotation-input").focus();
  await page.keyboard.press("Control+z");
  await expect.poll(() => text()).not.toContain("note-one");
});

test("conflict_reload_and_replay", async ({ page }) => {
  await open(page);
  let landed = false;
  await page.route("**/api/ops", async (route) => {
    if (!landed) {
      landed = true;
      const edit = runCli(project!, ["node", "set", "login/email", "text=Agent landed first"]);
      expect(edit.status, edit.stderr).toBe(0);
    }
    await route.continue();
  });
  await addNote(page, "mine survives", 1);
  await expect.poll(() => text()).toContain("mine survives");
  expect(text()).toContain("Agent landed first");
  await expect(page.getByTestId("annotation-error")).toHaveCount(0);
  await expect(page.getByTestId("status-error")).toHaveCount(0);
});

async function editThroughSender(page: Page, ops: Record<string, unknown>[], label: string): Promise<void> {
  const result = await page.evaluate(
    async ({ ops, label }) => {
      const sender = (globalThis as { __PROTODACTYL_OPS__?: { send: (batch: unknown[], label: string) => Promise<{ ok: boolean }> } }).__PROTODACTYL_OPS__;
      return sender!.send(ops, label);
    },
    { ops, label },
  );
  expect(result.ok).toBe(true);
}

async function openWithSender(page: Page): Promise<void> {
  await page.addInitScript(() => {
    (globalThis as { __PROTODACTYL_PERF__?: boolean }).__PROTODACTYL_PERF__ = true;
  });
  await page.goto(`${server!.url}#/screen/login`);
  await expect(page.getByTestId("canvas-image")).toBeVisible();
}

const setTitle = (text: string) => [{ op: "node.set", screen: "login", id: "title", set: { text } }];

test("undo_does_not_erase_agent_edit", async ({ page }) => {
  await openWithSender(page);
  await editThroughSender(page, setTitle("Mine"), "change text of title");
  await expect.poll(() => text()).toContain("Mine");

  const edit = runCli(project!, ["node", "set", "login/email", "text=Agent wrote this"]);
  expect(edit.status, edit.stderr).toBe(0);
  await expect.poll(() => text()).toContain("Agent wrote this");

  await page.keyboard.press("Control+z");
  await expect.poll(() => text()).not.toContain("Mine");
  expect(text()).toContain("Agent wrote this");
  expect(text()).toContain("Welcome back");
  await expect(page.getByTestId("last-activity")).toContainText("Undo: change text of title");

  await page.keyboard.press("Control+Shift+z");
  await expect.poll(() => text()).toContain("Mine");
  expect(text()).toContain("Agent wrote this");
  await expect(page.getByTestId("last-activity")).toContainText("Redo: change text of title");
});

test("undo_does_not_erase_an_agent_edit_to_another_field_of_the_same_node", async ({ page }) => {
  await openWithSender(page);
  await editThroughSender(page, setTitle("Mine"), "change text of title");
  await expect.poll(() => text()).toContain("Mine");

  const edit = runCli(project!, ["node", "set", "login/title", "opacity=0.5"]);
  expect(edit.status, edit.stderr).toBe(0);
  await expect.poll(() => text()).toContain("0.5");

  await page.keyboard.press("Control+z");
  await expect.poll(() => text()).not.toContain("Mine");
  expect(text()).toContain("0.5");
  expect(text()).toContain("Welcome back");
});

test("undo works through the shared history when the agent changed another screen", async ({ page }) => {
  await open(page);
  await addNote(page, "my note", 1);
  await expect.poll(() => text()).toContain("my note");
  const edit = runCli(project!, ["node", "set", "home/greeting", "text=Agent on home"]);
  expect(edit.status, edit.stderr).toBe(0);
  await expect(page.getByTestId("statusbar")).toContainText("home/greeting", { timeout: 5000 });

  await page.keyboard.press("Control+z");
  await expect.poll(() => text()).not.toContain("my note");
  const home = readFileSync(path.join(project!, "design", "screens", "home.json"), "utf8");
  expect(home).toContain("Agent on home");
});

test("undoing a note after the agent edited a node on the same screen works and keeps the agent's edit", async ({ page }) => {
  await open(page);
  await addNote(page, "my note", 1);
  await expect.poll(() => text()).toContain("my note");
  const edit = runCli(project!, ["node", "set", "login/email", "text=Agent wrote this"]);
  expect(edit.status, edit.stderr).toBe(0);
  await expect.poll(() => text()).toContain("Agent wrote this");

  await page.keyboard.press("Control+z");
  await expect.poll(() => text()).not.toContain("my note");
  expect(text()).toContain("Agent wrote this");
  await expect(page.getByTestId("annotation")).toHaveCount(0);
  await expect(page.getByTestId("last-activity")).toContainText("Undo: add note on title");

  await page.keyboard.press("Control+Shift+z");
  await expect.poll(() => text()).toContain("my note");
  expect(text()).toContain("Agent wrote this");
});

test("a refused undo shows the server's message and hint and changes nothing when the agent changed the same note", async ({ page }) => {
  await open(page);
  await addNote(page, "my note", 1);
  await expect.poll(() => text()).toContain("my note");
  const removed = runCli(project!, ["annotation", "rm", "login/title"]);
  expect(removed.status, removed.stderr).toBe(0);
  const added = runCli(project!, ["annotation", "add", "login/title", "agent note"]);
  expect(added.status, added.stderr).toBe(0);
  await expect.poll(() => text()).toContain("agent note");
  const before = bytes();

  await page.keyboard.press("Control+z");
  const error = page.getByTestId("status-error");
  await expect(error).toContainText("can't undo: screens/login.json changed since \"add note on title\"");
  await expect(error).toContainText("Another writer changed the same part of the design");
  await refusalOutlivesAgent(page, "Another writer changed the same part of the design", "While refused");
  expect(bytes().equals(before)).toBe(true);
  await expect(page.getByTestId("annotation")).toHaveCount(1);
});

test("a redo after the agent set the same field is refused with the reason and the agent's value stays", async ({ page }) => {
  await openWithSender(page);
  await editThroughSender(page, setTitle("Mine"), "change text of title");
  await expect.poll(() => text()).toContain("Mine");
  await page.keyboard.press("Control+z");
  await expect.poll(() => text()).not.toContain("Mine");
  const edit = runCli(project!, ["node", "set", "login/title", "text=Agent value"]);
  expect(edit.status, edit.stderr).toBe(0);
  await expect.poll(() => text()).toContain("Agent value");
  const before = bytes();

  await page.keyboard.press("Control+Shift+z");
  await expect(page.getByTestId("status-error")).toContainText("can't redo: screens/login.json changed since \"change text of title\"");
  expect(bytes().equals(before)).toBe(true);
  expect(text()).toContain("Agent value");
  expect(text()).not.toContain("Mine");
});

test("a redo after the agent edited another node applies and both survive", async ({ page }) => {
  await openWithSender(page);
  await editThroughSender(page, setTitle("Mine"), "change text of title");
  await expect.poll(() => text()).toContain("Mine");
  await page.keyboard.press("Control+z");
  await expect.poll(() => text()).not.toContain("Mine");
  const edit = runCli(project!, ["node", "set", "login/email", "text=Agent on email"]);
  expect(edit.status, edit.stderr).toBe(0);
  await expect.poll(() => text()).toContain("Agent on email");

  await page.keyboard.press("Control+Shift+z");
  await expect.poll(() => text()).toContain("Mine");
  expect(text()).toContain("Agent on email");
  await expect(page.getByTestId("last-activity")).toContainText("Redo: change text of title");
});

test("the activity list shows a CLI write made before the page loaded, and what the person did and undid", async ({ page }) => {
  const edit = runCli(project!, ["node", "set", "login/title", "text=Before the page"]);
  expect(edit.status, edit.stderr).toBe(0);
  await open(page);
  await page.getByTestId("activity-toggle").click();
  const rows = page.getByTestId("activity-row");
  await expect(rows).toHaveCount(1);
  await expect(rows.first()).toContainText("agent");
  await expect(rows.first()).toContainText("node set login/title");

  await addNote(page, "from the editor", 1);
  await expect(rows.first()).toContainText("add note on title");
  await expect(rows.first()).toContainText("you");
  await expect(rows).toHaveCount(2);

  await page.keyboard.press("Control+z");
  await expect(page.getByTestId("annotation")).toHaveCount(0);
  await expect(rows.filter({ hasText: "undone" })).toHaveCount(1);
  await expect(rows.filter({ hasText: "undone" })).toContainText("add note on title");
  await expect(rows).toHaveCount(2);
  await shot(page, "task-3b-activity-list.png");

  const second = runCli(project!, ["node", "set", "login/email", "text=After undo"]);
  expect(second.status, second.stderr).toBe(0);
  await expect(rows.first()).toContainText("node set login/email");
  await expect(rows.filter({ hasText: "node set login/email" })).toHaveCount(1);
});

const canvasUrl = (page: Page) =>
  page.evaluate(() => (document.querySelector('[data-testid="canvas-image"]') as HTMLCanvasElement).toDataURL());

async function canvasShows(page: Page, expected: string): Promise<void> {
  await expect.poll(() => canvasUrl(page)).toBe(expected);
}

async function canvasLeaves(page: Page, previous: string): Promise<string> {
  await expect.poll(async () => (await canvasUrl(page)) !== previous).toBe(true);
  return canvasUrl(page);
}

async function canvasMatchesDisk(page: Page): Promise<void> {
  const shown = await canvasUrl(page);
  await page.reload();
  await expect(page.getByTestId("canvas-image")).toBeVisible();
  await canvasShows(page, shown);
}

async function openForSteps(page: Page): Promise<string> {
  await openWithSender(page);
  await page.getByTestId("canvas-image").waitFor();
  let last = "";
  let steady = 0;
  await expect
    .poll(async () => {
      const url = await canvasUrl(page);
      steady = url === last && url.length > 2000 ? steady + 1 : 0;
      last = url;
      return steady >= 8;
    }, { intervals: [100] })
    .toBe(true);
  return last;
}

test("undo, redo, undo, redo walk the canvas and the file through both states", async ({ page }) => {
  const original = bytes();
  const a = await openForSteps(page);
  await editThroughSender(page, setTitle("Mine"), "change text of title");
  const b = await canvasLeaves(page, a);
  const edited = bytes();
  for (let round = 0; round < 2; round += 1) {
    await page.keyboard.press("Control+z");
    await canvasShows(page, a);
    await expect.poll(() => bytes().equals(original)).toBe(true);
    await page.keyboard.press("Control+Shift+z");
    await canvasShows(page, b);
    await expect.poll(() => bytes().equals(edited)).toBe(true);
  }
  await expect(page.getByTestId("status-error")).toHaveCount(0);
});

test("the same walk with an agent write to another node of the screen between every pair of steps keeps the agent's value on the canvas and on disk", async ({ page }) => {
  const a = await openForSteps(page);
  await editThroughSender(page, setTitle("Mine"), "change text of title");
  let seen = await canvasLeaves(page, a);
  const agent = async (value: string) => {
    const edit = runCli(project!, ["node", "set", "login/email", `props.label=${value}`]);
    expect(edit.status, edit.stderr).toBe(0);
    await expect.poll(() => text()).toContain(value);
    seen = await canvasLeaves(page, seen);
  };
  const person = async (key: string, mine: boolean, last: string) => {
    await page.keyboard.press(key);
    if (mine) await expect.poll(() => text()).toContain("Mine");
    else await expect.poll(() => text()).not.toContain("Mine");
    seen = await canvasLeaves(page, seen);
    expect(text()).toContain(last);
  };
  await agent("Agent one");
  await person("Control+z", false, "Agent one");
  await agent("Agent two");
  await person("Control+Shift+z", true, "Agent two");
  await agent("Agent three");
  await person("Control+z", false, "Agent three");
  await agent("Agent four");
  await person("Control+Shift+z", true, "Agent four");
  await expect(page.getByTestId("status-error")).toHaveCount(0);
  await canvasMatchesDisk(page);
});

test("the same walk with an agent write to the same field is refused, with the message visible, and the agent's value stays on disk and on the canvas", async ({ page }) => {
  const a = await openForSteps(page);
  await editThroughSender(page, setTitle("Mine"), "change text of title");
  let seen = await canvasLeaves(page, a);
  const edit = runCli(project!, ["node", "set", "login/title", "text=Agent value"]);
  expect(edit.status, edit.stderr).toBe(0);
  await expect.poll(() => text()).toContain("Agent value");
  seen = await canvasLeaves(page, seen);
  const before = bytes();

  await page.keyboard.press("Control+z");
  await expect(page.getByTestId("status-error")).toContainText("can't undo: screens/login.json changed since \"change text of title\"");
  await refusalOutlivesAgent(page, "can't undo: screens/login.json changed since \"change text of title\"", "While refused");
  expect(bytes().equals(before)).toBe(true);
  await canvasShows(page, seen);

  const second = runCli(project!, ["node", "set", "login/title", "text=Agent value again"]);
  expect(second.status, second.stderr).toBe(0);
  await expect.poll(() => text()).toContain("Agent value again");
  seen = await canvasLeaves(page, seen);
  const refusedAgain = page.waitForResponse((response) => response.url().endsWith("/api/undo") && response.status() === 409);
  await page.keyboard.press("Control+z");
  await refusedAgain;
  await expect(page.getByTestId("status-error")).toContainText("can't undo");
  expect(text()).toContain("Agent value again");
  await canvasShows(page, seen);
  await canvasMatchesDisk(page);
});

test("a redo refused because the agent set the same field leaves the agent's value on disk and on the canvas", async ({ page }) => {
  const a = await openForSteps(page);
  await editThroughSender(page, setTitle("Mine"), "change text of title");
  const b = await canvasLeaves(page, a);
  await page.keyboard.press("Control+z");
  await canvasShows(page, a);
  const edit = runCli(project!, ["node", "set", "login/title", "text=Agent value"]);
  expect(edit.status, edit.stderr).toBe(0);
  await expect.poll(() => text()).toContain("Agent value");
  const seen = await canvasLeaves(page, a);
  expect(seen).not.toBe(b);
  const before = bytes();

  await page.keyboard.press("Control+Shift+z");
  await expect(page.getByTestId("status-error")).toContainText("can't redo: screens/login.json changed since \"change text of title\"");
  expect(bytes().equals(before)).toBe(true);
  await canvasShows(page, seen);
});

test("undoing an added node is refused when the agent edited that node, and the node stays", async ({ page }) => {
  const original = await openForSteps(page);
  await editThroughSender(
    page,
    [{ op: "node.add", screen: "login", parent: "root", index: 1, node: { id: "extra", type: "text", text: "Extra line" } }],
    "add node extra",
  );
  await expect.poll(() => text()).toContain("Extra line");
  const added = await canvasLeaves(page, original);
  const edit = runCli(project!, ["node", "set", "login/extra", "text=Agent edited extra"]);
  expect(edit.status, edit.stderr).toBe(0);
  await expect.poll(() => text()).toContain("Agent edited extra");
  const before = bytes();
  const shown = await canvasLeaves(page, added);

  await page.keyboard.press("Control+z");
  await expect(page.getByTestId("status-error")).toContainText("can't undo");
  expect(bytes().equals(before)).toBe(true);
  expect(text()).toContain("Agent edited extra");
  await canvasShows(page, shown);
  expect(shown).not.toBe(original);
});

test("redoing a deleted node is refused when the agent edited it after the undo, and the agent's edit stays", async ({ page }) => {
  const original = await openForSteps(page);
  await editThroughSender(page, [{ op: "node.rm", screen: "login", id: "spacer" }], "delete node spacer");
  await expect.poll(() => text()).not.toContain('"spacer"');
  const deleted = await canvasLeaves(page, original);
  await page.keyboard.press("Control+z");
  await expect.poll(() => text()).toContain('"spacer"');
  await canvasShows(page, original);
  expect(deleted).not.toBe(original);
  const edit = runCli(project!, ["node", "set", "login/spacer", "opacity=0.5"]);
  expect(edit.status, edit.stderr).toBe(0);
  await expect.poll(() => text()).toContain("0.5");
  const before = bytes();

  await page.keyboard.press("Control+Shift+z");
  await expect(page.getByTestId("status-error")).toContainText("can't redo");
  await expect(page.getByTestId("status-error")).toContainText("make the change again by hand");
  await refusalOutlivesAgent(page, "make the change again by hand", "While refused");
  await page.getByTestId("status-error-dismiss").click();
  await expect(page.getByTestId("status-error")).toHaveCount(0);
  expect(bytes().equals(before)).toBe(true);
  expect(text()).toContain('"spacer"');
  expect(text()).toContain("0.5");
  await canvasShows(page, original);
});

test("undoing a note added to a node that already has one, after the agent edited the screen, removes only that note", async ({ page }) => {
  const first = runCli(project!, ["annotation", "add", "login/title", "agent note"]);
  expect(first.status, first.stderr).toBe(0);
  await open(page);
  await expect(page.getByTestId("annotation")).toHaveCount(1);
  await addNote(page, "my note", 2);
  await expect.poll(() => text()).toContain("my note");
  const edit = runCli(project!, ["node", "set", "login/email", "text=Agent edit"]);
  expect(edit.status, edit.stderr).toBe(0);
  await expect.poll(() => text()).toContain("Agent edit");

  await page.keyboard.press("Control+z");
  await expect.poll(() => text()).not.toContain("my note");
  expect(text()).toContain("agent note");
  expect(text()).toContain("Agent edit");
  await expect(page.getByTestId("annotation")).toHaveCount(1);
  await expect(page.getByTestId("status-error")).toHaveCount(0);
});
