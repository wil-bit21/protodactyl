import { expect, test, type Page } from "@playwright/test";
import { cleanup, copyFixture, startServer, type RunningServer } from "./support/server";

let server: RunningServer | null = null;
let project: string | null = null;

test.use({ viewport: { width: 1280, height: 560 } });

test.beforeAll(async () => {
  project = copyFixture("basic");
  server = await startServer(project);
});

test.afterAll(() => cleanup(server, project));

const pageSize = (page: Page) =>
  page.evaluate(() => ({ wide: document.documentElement.scrollWidth - innerWidth, tall: document.documentElement.scrollHeight - innerHeight, top: scrollY }));

test("rows keep the icon beside the name on one line", async ({ page }) => {
  await page.goto(`${server!.url}#/screen/login`);
  await expect(page.getByTestId("canvas-image")).toBeVisible();
  const uneven = await page.locator(".screen-row, .layer-row").evaluateAll((rows) =>
    rows
      .filter((row) => {
        const box = row.getBoundingClientRect();
        const middle = box.top + box.height / 2;
        return [...row.querySelectorAll(":scope > svg, :scope > .name, :scope > .layer-label")].some((part) => {
          const own = part.getBoundingClientRect();
          return own.height > 0 && Math.abs(own.top + own.height / 2 - middle) > 2;
        });
      })
      .map((row) => row.getAttribute("data-testid")),
  );
  expect(uneven).toEqual([]);
});

test("the page itself never scrolls in any view", async ({ page }) => {
  await page.goto(`${server!.url}#/screen/login`);
  await expect(page.getByTestId("canvas-image")).toBeVisible();
  await page.locator(".layer-row").last().click();
  expect(await pageSize(page)).toEqual({ wide: 0, tall: 0, top: 0 });
  await page.getByTestId("flows-button").click();
  await expect(page.getByTestId("preview-button")).toBeVisible();
  expect(await pageSize(page)).toEqual({ wide: 0, tall: 0, top: 0 });
});
