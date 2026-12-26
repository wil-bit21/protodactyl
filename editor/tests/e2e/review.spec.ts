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

test("reviews a screen and follows an agent edit", async ({ page }) => {
  await page.goto(server!.url);

  const screens = page.getByTestId("screens-panel");
  await expect(screens.getByTestId("screen-login")).toBeVisible();
  await expect(screens.getByTestId("state-login@error")).toBeVisible();
  await expect(screens.getByTestId("state-login@loading")).toBeVisible();

  await screens.getByTestId("state-login@error").click();
  await expect(page.getByTestId("canvas-stage")).toBeVisible();
  await page.getByTestId("layer-submit").click();
  const inspector = page.getByTestId("inspector");
  await expect(inspector.getByTestId("inspector-id")).toHaveText("submit");
  await expect(inspector).toContainText("color.primary");
  await expect(page.getByTestId("outline-selected")).toBeVisible();
  const stroke = await page.getByTestId("outline-selected").evaluate((element) => getComputedStyle(element).stroke);
  const accent = await page.evaluate(() => {
    const probe = document.createElement("span");
    probe.style.color = "var(--accent)";
    document.body.appendChild(probe);
    const value = getComputedStyle(probe).color;
    probe.remove();
    return value;
  });
  expect(stroke).toBe(accent);

  const result = runCli(project!, ["node", "set", "login/title", "text=Hello"]);
  expect(result.status, result.stderr).toBe(0);

  await expect(page.getByTestId("layer-title")).toHaveClass(/pulse/, { timeout: 2000 });
  await expect(page.getByTestId("statusbar")).toContainText("login/title", { timeout: 2000 });
});
