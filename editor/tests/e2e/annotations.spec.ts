import { expect, test, type Page } from "@playwright/test";
import { cleanup, copyFixture, runCli, startServer, type RunningServer } from "./support/server";

let server: RunningServer | null = null;
let project: string | null = null;

test.beforeAll(async () => {
  project = copyFixture("basic");
  server = await startServer(project);
});

test.afterAll(() => {
  cleanup(server, project);
});

async function addNote(page: Page, text: string, count: number): Promise<void> {
  await page.getByTestId("annotation-input").fill(text);
  await page.getByTestId("annotation-add").click();
  await expect(page.getByTestId("annotation")).toHaveCount(count);
  await expect(page.getByTestId("annotation-error")).toHaveCount(0);
}

test("notes survive an agent edit to another screen and a quick second note", async ({ page }) => {
  await page.goto(`${server!.url}#/screen/login`);
  await expect(page.getByTestId("canvas-image")).toBeVisible();
  await page.getByTestId("layer-title").click();
  await expect(page.getByTestId("inspector-id")).toHaveText("title");

  await addNote(page, "first note", 1);
  await addNote(page, "second note", 2);

  const edit = runCli(project!, ["node", "set", "home/greeting", "text=Edited by agent"]);
  expect(edit.status, edit.stderr).toBe(0);
  await expect(page.getByTestId("statusbar")).toContainText("home/greeting", { timeout: 5000 });

  await addNote(page, "third note", 3);
  await page.getByTestId("annotation-input").fill("fourth note");
  await page.getByTestId("annotation-add").click();
  await expect(page.getByTestId("annotation")).toHaveCount(4);
  await expect(page.getByTestId("annotation-error")).toHaveCount(0);
});

test("an agent edit to the same screen is picked up before the next note", async ({ page }) => {
  await page.goto(`${server!.url}#/screen/login`);
  await expect(page.getByTestId("canvas-image")).toBeVisible();
  await page.getByTestId("layer-title").click();
  const before = await page.getByTestId("annotation").count();
  const edit = runCli(project!, ["node", "set", "login/title", "text=Agent wins"]);
  expect(edit.status, edit.stderr).toBe(0);
  await expect(page.getByTestId("statusbar")).toContainText("login/title", { timeout: 5000 });
  await addNote(page, "after the agent", before + 1);
});
