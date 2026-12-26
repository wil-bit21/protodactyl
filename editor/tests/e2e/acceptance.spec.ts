import { expect, test, type Page } from "@playwright/test";
import { expoReviewProject, type ReviewProject } from "./support/acceptance";
import { cleanup, startServer, type RunningServer } from "./support/server";

let review: ReviewProject;
let server: RunningServer;

test.beforeAll(async () => {
  review = expoReviewProject();
  server = await startServer(review.project);
});

test.afterAll(() => {
  cleanup(server ?? null, review?.project ?? null);
});

async function paints(page: Page): Promise<number> {
  return page.evaluate(() => performance.getEntriesByName("protodactyl:painted").length);
}

async function painted(page: Page, before: number) {
  await page.waitForFunction((count) => performance.getEntriesByName("protodactyl:painted").length > count, before);
  await expect(page.getByTestId("canvas-error")).toHaveCount(0);
  const size = await page.getByTestId("canvas-image").evaluate((element) => {
    const canvas = element as HTMLCanvasElement;
    return { width: canvas.width, height: canvas.height };
  });
  expect(size.width).toBeGreaterThan(0);
  expect(size.height).toBeGreaterThan(0);
}

test("person_reviews_everything", async ({ page }) => {
  const problems: string[] = [];
  page.on("console", (message) => {
    if (message.type() === "error") problems.push(`console: ${message.text()}`);
  });
  page.on("pageerror", (error) => problems.push(`pageerror: ${error.message}`));
  page.on("requestfailed", (request) => {
    if (request.failure()?.errorText !== "net::ERR_ABORTED") problems.push(`request failed: ${request.url()}`);
  });

  await page.addInitScript(() => {
    (globalThis as { __PROTODACTYL_PERF__?: boolean }).__PROTODACTYL_PERF__ = true;
  });
  await page.goto(server.url);
  const panel = page.getByTestId("screens-panel");
  await expect(panel.getByTestId("screen-login")).toBeVisible();
  await expect(panel.getByTestId("screen-welcome")).toBeVisible();

  const ids = await panel
    .locator('[data-testid^="screen-"], [data-testid^="state-"]')
    .evaluateAll((elements) => elements.map((element) => element.getAttribute("data-testid") as string));
  expect(ids).toEqual(expect.arrayContaining(["screen-login", "screen-home", "screen-welcome"]));
  expect(ids.some((id) => id.startsWith("state-"))).toBe(true);

  await painted(page, 0);
  const current = panel.locator('[role="option"][aria-selected="true"]');
  await expect(current).toHaveCount(1);
  const first = (await current.getAttribute("data-testid")) as string;
  const order = [...ids.filter((id) => id !== first), first];
  expect(order).toHaveLength(ids.length);

  for (const id of order) {
    let before = await paints(page);
    await panel.getByTestId(id).click();
    await expect(page.getByTestId("canvas-stage")).toBeVisible();
    await painted(page, before);

    const layer = page.locator('[data-testid^="layer-"]').first();
    await layer.click();
    await expect(page.getByTestId("inspector")).toBeVisible();
    await expect(page.getByTestId("outline-selected")).toBeVisible();

    const toggle = page.getByTestId("mode-toggle");
    await expect(toggle).toBeEnabled();
    for (let step = 0; step < 2; step += 1) {
      before = await paints(page);
      await toggle.click();
      await painted(page, before);
    }
  }

  await page.getByTestId("flows-button").click();
  await expect(page.getByTestId("flow-card-login")).toBeVisible();
  await expect(page.getByTestId("flow-arrow-0")).toBeVisible();
  await page.getByTestId("preview-button").click();
  const preview = page.getByTestId("preview");
  await expect(preview).toHaveAttribute("data-screen", "login");
  await expect(preview).toHaveAttribute("data-ready", "true");
  await page.getByTestId("preview-node-login-submit").click();
  await expect(preview).toHaveAttribute("data-screen", "home");
  await expect(preview).toHaveAttribute("data-ready", "true");
  await page.getByTestId("preview-back").click();
  await expect(preview).toHaveAttribute("data-screen", "login");
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("preview")).toHaveCount(0);

  await page.getByTestId("compare-button").click();
  await expect(page.getByTestId("compare-view")).toHaveAttribute("data-ready", "true");
  expect(page.url()).toContain(`#/compare/${review.compareDir}`);
  await expect(page.getByTestId("compare-summary-line")).toBeVisible();
  const finding = page.getByTestId("finding-row").first();
  await expect(finding).toBeVisible();
  await finding.click();
  await expect(page.getByTestId("compare-outline-mockup")).toBeVisible();
  for (const mode of ["side", "overlay", "heatmap"]) {
    await page.getByTestId(`compare-mode-${mode}`).click();
    await expect(page.getByTestId("compare-view")).toHaveAttribute("data-mode", mode === "side" ? "side-by-side" : mode);
  }

  await page.getByTestId("import-button").click();
  await expect(page.getByTestId("import-view")).toHaveAttribute("data-ready", "true");
  expect(page.url()).toContain(`#/import/${review.importDir}`);
  await expect(page.getByTestId("import-panel")).toBeVisible();
  const row = page.locator('[data-testid^="import-row-"]').first();
  await expect(row).toBeVisible();
  await row.click();
  await expect(page.getByTestId("outline-selected")).toBeVisible();

  expect(problems).toEqual([]);
});
