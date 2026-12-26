import { expect, test } from "@playwright/test";
import { nodeIn, openLogin, pick } from "./support/manipulate";
import { cleanup, copyFixture, runCli, startServer, type RunningServer } from "./support/server";

let server: RunningServer | null = null;
let project: string | null = null;

test.beforeEach(async () => {
  project = copyFixture("basic");
  server = await startServer(project);
});

test.afterEach(() => {
  cleanup(server, project);
});

test("edit_to_file_to_cli", async ({ page }) => {
  await openLogin(page, server!.url);
  await pick(page, "title");
  const field = page.getByTestId("input-text");
  await field.fill("Good to see you");
  await field.press("Tab");
  await expect.poll(() => nodeIn(project!, "title")?.text).toBe("Good to see you");
  const shown = runCli(project!, ["inspect", "login", "--node", "title", "--json"]);
  expect(shown.status, shown.stderr).toBe(0);
  expect(JSON.parse(shown.stdout).data.root.text).toBe("Good to see you");
});

test("cli_to_file_to_editor", async ({ page }) => {
  await openLogin(page, server!.url);
  await pick(page, "title");
  const opacity = page.getByTestId("input-opacity");
  await opacity.focus();
  await expect(opacity).toBeFocused();
  const outline = page.getByTestId("outline-selected");
  const before = (await outline.boundingBox())!;
  let loads = 0;
  page.on("load", () => (loads += 1));

  const edit = runCli(project!, ["node", "set", "login/title", "text=Changed by the agent in two lines of a long heading"]);
  const written = Date.now();
  expect(edit.status, edit.stderr).toBe(0);
  await expect(page.getByTestId("outline-pulse")).toBeVisible({ timeout: 1000 });
  await expect(page.getByTestId("input-text")).toHaveValue("Changed by the agent in two lines of a long heading", { timeout: 1000 });
  expect(Date.now() - written).toBeLessThan(1500);
  await expect.poll(async () => (await outline.boundingBox())!.height).toBeGreaterThan(before.height);
  await expect(page.getByTestId("last-activity")).toContainText("agent edited login/title");
  await expect(page.getByTestId("inspector-id")).toHaveText("title");
  await expect(opacity).toBeFocused();
  expect(loads).toBe(0);
});
