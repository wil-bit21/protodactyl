import { expect, test, type Page } from "@playwright/test";
import { cleanup, copyFixture, startServer, type RunningServer } from "./support/server";

let server: RunningServer | null = null;
let project: string | null = null;

test.beforeAll(async () => {
  project = copyFixture("basic");
  server = await startServer(project);
});

test.afterAll(() => cleanup(server, project));

const ground = (page: Page) => page.evaluate(() => getComputedStyle(document.querySelector(".topbar")!.parentElement!).backgroundColor);
const LIGHT = "rgb(250, 250, 250)";
const DARK = "rgb(23, 23, 23)";

test("the editor follows the system theme until one is chosen, and remembers the choice", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "light" });
  await page.goto(`${server!.url}#/screen/login`);
  await expect(page.getByTestId("canvas-image")).toBeVisible();
  expect(await ground(page)).toBe(LIGHT);
  await page.emulateMedia({ colorScheme: "dark" });
  await expect.poll(() => ground(page)).toBe(DARK);

  const toggle = page.getByTestId("theme-toggle");
  await expect(toggle).toHaveAttribute("data-theme-choice", "system");
  await toggle.click();
  await expect(toggle).toHaveAttribute("data-theme-choice", "light");
  await expect.poll(() => ground(page)).toBe(LIGHT);
  await page.reload();
  await expect(page.getByTestId("theme-toggle")).toHaveAttribute("data-theme-choice", "light");
  expect(await ground(page)).toBe(LIGHT);
  await page.getByTestId("theme-toggle").click();
  await expect.poll(() => ground(page)).toBe(DARK);
});
