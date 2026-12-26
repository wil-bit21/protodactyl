import { readFileSync } from "node:fs";
import path from "node:path";
import { expect, test, type Locator, type Page } from "@playwright/test";
import { authorProject, pixelOf } from "./support/authored";
import { cleanup, runCli, startServer, type RunningServer } from "./support/server";

const MIDDLE = { x: 0.5, y: 0.5 };

let server: RunningServer | null = null;
let project: string | null = null;

test.beforeAll(async () => {
  project = authorProject({ screens: { account: {}, night: { mode: "dark" } } });
  server = await startServer(project);
});

test.afterAll(() => {
  cleanup(server, project);
});

async function cliPixel(page: Page, screen: string, mode: string): Promise<number[]> {
  const out = path.join(project!, `${screen}-${mode}.png`);
  const made = runCli(project!, ["render", screen, "--mode", mode, "--frame", "--no-system-ui", "--scale", "1", "--out", out]);
  expect(made.status, made.stderr).toBe(0);
  return pixelOf(page, readFileSync(out), MIDDLE);
}

const shown = async (page: Page, target: Locator) => pixelOf(page, await target.screenshot(), MIDDLE);

test("a root with no fill shows the backdrop of the command-line render", async ({ page }) => {
  await page.goto(`${server!.url}#/screen/account`);
  const canvas = page.getByTestId("canvas-image");
  await expect(canvas).toBeVisible();
  const light = await cliPixel(page, "account", "light");
  const dark = await cliPixel(page, "account", "dark");
  expect(light).not.toEqual(dark);
  await expect.poll(() => shown(page, canvas)).toEqual(light);
  await page.getByTestId("canvas-mode-toggle").click();
  await expect.poll(() => shown(page, canvas)).toEqual(dark);
});

test("flow thumbnails show the same backdrop in both modes", async ({ page }) => {
  await page.goto(`${server!.url}#/flows`);
  const thumb = (id: string) => page.getByTestId(`flow-card-${id}`).locator("canvas");
  await expect(thumb("account")).toBeVisible();
  const light = await cliPixel(page, "account", "light");
  const dark = await cliPixel(page, "night", "dark");
  await expect.poll(() => shown(page, thumb("account"))).toEqual(light);
  await expect.poll(() => shown(page, thumb("night"))).toEqual(dark);
});

test("preview shows the same backdrop in both modes", async ({ page }) => {
  for (const [screen, mode] of [
    ["account", "light"],
    ["night", "dark"],
  ]) {
    await page.goto(`${server!.url}#/screen/${screen}`);
    await expect(page.getByTestId("canvas-image")).toBeVisible();
    await page.getByTestId("flows-button").click();
    await page.getByTestId("preview-button").click();
    await expect(page.getByTestId("preview")).toHaveAttribute("data-screen", screen);
    await expect(page.getByTestId("preview")).toHaveAttribute("data-ready", "true");
    const wanted = await cliPixel(page, screen, mode);
    await expect.poll(() => shown(page, page.getByTestId("canvas-image"))).toEqual(wanted);
    await page.getByTestId("preview-exit").click();
  }
});

test("a project with no target makes no context request and says how to set one", async ({ page }) => {
  const asked: string[] = [];
  const failed: string[] = [];
  page.on("request", (request) => {
    if (request.url().includes("/api/context/")) asked.push(request.url());
  });
  page.on("console", (message) => {
    if (message.type() === "error") failed.push(message.text());
  });
  await page.goto(`${server!.url}#/screen/account`);
  await expect(page.getByTestId("canvas-image")).toBeVisible();
  await expect(page.getByTestId("inspector-no-target")).toContainText("protodactyl config set");
  expect(asked).toEqual([]);
  expect(failed).toEqual([]);

  expect(runCli(project!, ["config", "set", 'targets=["flutter"]']).status).toBe(0);
  await expect(page.getByTestId("inspector-tagging")).toContainText("flutter");
  await expect(page.getByTestId("inspector-no-target")).toHaveCount(0);
  expect(runCli(project!, ["config", "set", "targets=[]"]).status).toBe(0);
});
