import { expect, test } from "@playwright/test";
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

test("loads, renders a screen and follows one websocket change", async ({ page }) => {
  await page.goto(server!.url);
  await expect(page.getByTestId("screens-panel").getByTestId("screen-login")).toBeVisible();
  await page.getByTestId("screens-panel").getByTestId("screen-login").click();
  await expect(page.getByTestId("canvas-image")).toBeVisible();
  await expect(page.getByTestId("canvas-error")).toHaveCount(0);
  const size = await page.getByTestId("canvas-image").evaluate((element) => {
    const canvas = element as HTMLCanvasElement;
    return { width: canvas.width, height: canvas.height };
  });
  expect(size.width).toBeGreaterThan(0);
  expect(size.height).toBeGreaterThan(0);
  await expect(page.getByTestId("live-indicator")).toContainText("live");

  const result = runCli(project!, ["node", "set", "login/title", "text=Smoke"]);
  expect(result.status, result.stderr).toBe(0);
  await expect(page.getByTestId("statusbar")).toContainText("login/title", { timeout: 5000 });
});
