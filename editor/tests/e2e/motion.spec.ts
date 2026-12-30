import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { expect, test, type Page } from "@playwright/test";
import { pixelOf } from "./support/authored";
import { cleanup, runCli, startServer, type RunningServer } from "./support/server";

let server: RunningServer | null = null;
let project: string | null = null;

const frame = (id: string, fill: string, children: unknown[]) => ({
  schema: "protodactyl/1",
  id,
  device: "pixel-8",
  root: { id: "root", type: "frame", layout: { mode: "column", padding: [60, 0, 0, 0], gap: 0 }, size: { w: "fill", h: "fill" }, fill, children },
});

test.beforeAll(async () => {
  project = mkdtempSync(path.join(tmpdir(), "protodactyl-e2e-"));
  expect(runCli(project, ["init"]).status).toBe(0);
  const write = (name: string, value: unknown) => writeFileSync(path.join(project!, "design", name), `${JSON.stringify(value, null, 2)}\n`);
  const rows = Array.from({ length: 12 }, (_, index) => ({ id: `row${index}`, type: "rect", size: { w: "fill", h: 90 }, fill: index % 2 ? "#DDDDDD" : "#BBBBBB" }));
  write("screens/list.json", {
    ...frame("list", "#FFFFFF", [
      { id: "go", type: "rect", size: { w: "fill", h: 80 }, fill: "#FFFFFF" },
      { id: "rows", type: "frame", layout: { mode: "column" }, size: { w: "fill", h: "fill" }, scroll: { axis: "y" }, children: rows },
    ]),
  });
  write("screens/next.json", frame("next", "#112233", [{ id: "back", type: "rect", size: { w: "fill", h: 80 }, fill: "#112233" }]));
  write("screens/busy.json", frame("busy", "#FFFFFF", [{ id: "bar", type: "rect", size: { w: "fill", h: 300 }, fill: "#000000", motion: { loop: { type: "pulse", duration: 700 } } }]));
  write("flows.json", {
    schema: "protodactyl/1",
    start: "list",
    links: [
      { from: "list/go", on: "tap", action: "navigate", to: "next", transition: { type: "slide", duration: 2400, easing: "linear" } },
      { from: "list/row11", on: "tap", action: "navigate", to: "busy", transition: { type: "instant", duration: 0 } },
      { from: "next/back", on: "tap", action: "back" },
    ],
  });
  const valid = runCli(project, ["validate"]);
  expect(valid.status, valid.stdout + valid.stderr).toBe(0);
  server = await startServer(project);
});

test.afterAll(() => cleanup(server, project));

async function preview(page: Page) {
  await page.goto(`${server!.url}#/flows`);
  await page.getByTestId("preview-button").click();
  await expect(page.getByTestId("preview")).toHaveAttribute("data-ready", "true");
  await expect(page.getByTestId("preview-node-list-go")).toBeVisible();
}

const at = async (page: Page, x: number, y: number) => (await pixelOf(page, await page.getByTestId("canvas-image").screenshot(), { x, y })).slice(0, 3);
const DARK = [0x11, 0x22, 0x33];

test("a slide brings the next screen in from the right and back takes it away again", async ({ page }) => {
  await preview(page);
  await page.getByTestId("preview-node-list-go").click();
  await page.waitForTimeout(900);
  expect(await at(page, 0.93, 0.7)).toEqual(DARK);
  expect(await at(page, 0.08, 0.7)).not.toEqual(DARK);
  await expect.poll(() => at(page, 0.08, 0.7)).toEqual(DARK);
  await page.getByTestId("preview-node-next-back").click();
  await page.waitForTimeout(900);
  expect(await at(page, 0.93, 0.7)).toEqual(DARK);
  expect(await at(page, 0.08, 0.7)).not.toEqual(DARK);
  await expect.poll(() => at(page, 0.93, 0.7)).not.toEqual(DARK);
});

test("the wheel and a drag scroll a list, and its tap areas follow", async ({ page }) => {
  await preview(page);
  const last = page.getByTestId("preview-node-list-row11");
  await expect(last).toHaveCount(0);
  const box = (await page.getByTestId("canvas-image").boundingBox())!;
  const middle = { x: box.x + box.width / 2, y: box.y + box.height * 0.7 };
  await page.mouse.move(middle.x, middle.y);
  await page.mouse.wheel(0, 4000);
  await expect(last).toBeVisible();
  const before = (await last.boundingBox())!;
  await page.mouse.down();
  await page.mouse.move(middle.x, middle.y + 20, { steps: 4 });
  await page.waitForTimeout(150);
  await page.mouse.up();
  await expect.poll(async () => (await last.boundingBox())!.y - before.y).toBeGreaterThan(8);
  await expect(page.getByTestId("preview")).toHaveAttribute("data-screen", "list");
  await last.click();
  await expect(page.getByTestId("preview")).toHaveAttribute("data-screen", "busy");
});

test("a loop keeps moving, and stands still for people who ask for less motion", async ({ page }) => {
  const shades = async () => {
    const seen = new Set<string>();
    for (let index = 0; index < 6; index += 1) {
      seen.add((await at(page, 0.5, 0.2)).join());
      await page.waitForTimeout(90);
    }
    return seen.size;
  };
  const busy = async () => {
    await preview(page);
    await page.mouse.move(720, 600);
    await page.mouse.wheel(0, 4000);
    await page.getByTestId("preview-node-list-row11").click();
    await expect(page.getByTestId("preview")).toHaveAttribute("data-screen", "busy");
  };
  await busy();
  expect(await shades()).toBeGreaterThan(1);
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.reload();
  await busy();
  expect(await shades()).toBe(1);
});

test("restart goes back to the first screen", async ({ page }) => {
  await preview(page);
  await page.getByTestId("preview-node-list-go").click();
  await expect(page.getByTestId("preview")).toHaveAttribute("data-screen", "next");
  await page.getByTestId("preview-restart").click();
  await expect(page.getByTestId("preview")).toHaveAttribute("data-screen", "list");
  await expect(page.getByTestId("preview-back")).toBeDisabled();
});
