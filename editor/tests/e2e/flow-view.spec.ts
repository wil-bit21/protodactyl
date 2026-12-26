import { expect, test, type Page } from "@playwright/test";
import { authorProject } from "./support/authored";
import { shot } from "./support/manipulate";
import { cleanup, startServer, type RunningServer } from "./support/server";

const DEVICES: Record<string, { w: number; h: number }> = {
  start: { w: 412, h: 915 },
  board: { w: 1440, h: 900 },
  stats: { w: 1440, h: 900 },
};

let server: RunningServer | null = null;
let project: string | null = null;

test.beforeAll(async () => {
  project = authorProject({
    screens: { start: { fill: "#FFFFFF" }, board: { device: "web-desktop", fill: "#FFFFFF" }, stats: { device: "web-desktop", fill: "#FFFFFF" } },
    start: "start",
    links: [
      { from: "start/go", on: "tap", action: "navigate", to: "board" },
      { from: "board/go", on: "tap", action: "navigate", to: "stats" },
    ],
  });
  server = await startServer(project);
});

test.afterAll(() => {
  cleanup(server, project);
});

async function open(page: Page) {
  await page.goto(`${server!.url}#/flows`);
  await expect(page.getByTestId("flow-card-stats")).toBeVisible();
  await expect.poll(() => page.getByTestId("flow-card-stats").locator("canvas").evaluate((canvas) => (canvas as HTMLCanvasElement).width)).toBeGreaterThan(400);
}

const boxOf = async (page: Page, id: string, inner = "") => (await page.locator(`[data-testid="flow-card-${id}"] ${inner}`.trim()).boundingBox())!;

const inside = (box: { x: number; y: number; width: number; height: number }, view: { x: number; y: number; width: number; height: number }) =>
  box.x >= view.x - 1 && box.y >= view.y - 1 && box.x + box.width <= view.x + view.width + 1 && box.y + box.height <= view.y + view.height + 1;

test("flow_cards_take_the_shape_of_their_device", async ({ page }) => {
  await open(page);
  for (const [id, device] of Object.entries(DEVICES)) {
    const frame = await boxOf(page, id, ".flow-thumb");
    const picture = await boxOf(page, id, "canvas");
    expect(Math.abs(frame.width * (device.h / device.w) - frame.height), id).toBeLessThanOrEqual(1);
    expect(Math.abs(picture.width - frame.width), id).toBeLessThanOrEqual(0.5);
    expect(Math.abs(picture.height - frame.height), id).toBeLessThanOrEqual(0.5);
  }
  const phone = await boxOf(page, "start");
  const desktop = await boxOf(page, "board");
  expect(phone.width).toBeGreaterThanOrEqual(200);
  expect(desktop.width).toBeLessThanOrEqual(phone.width * 2.5);
});

test("every card is visible after fit and reachable at full size", async ({ page }) => {
  await open(page);
  const view = (await page.getByTestId("flow-map").boundingBox())!;
  await page.getByTestId("flow-card-stats").focus();
  await expect.poll(async () => inside(await boxOf(page, "stats"), view)).toBe(true);

  await page.getByTestId("flow-fit").click();
  for (const id of Object.keys(DEVICES)) await expect.poll(async () => inside(await boxOf(page, id), view)).toBe(true);
  await shot(page, "task-7b-flow-three-screens.png");

  await page.getByTestId("flow-card-start").focus();
  await page.keyboard.press("Tab");
  await expect(page.getByTestId("flow-card-board")).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(page.getByTestId("flow-card-stats")).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/#\/screen\/stats/);
});

test("an arrow starts at its node", async ({ page }) => {
  await open(page);
  for (const [index, id] of ["start", "board"].entries()) {
    const picture = await boxOf(page, id, "canvas");
    const line = page.getByTestId(`flow-arrow-${index}`).locator("line");
    const from = await line.evaluate((element) => {
      const shape = element as SVGLineElement;
      const at = new DOMPoint(shape.x1.baseVal.value, shape.y1.baseVal.value).matrixTransform(shape.getScreenCTM()!);
      return { x: at.x, y: at.y };
    });
    const device = DEVICES[id];
    const scale = picture.width / device.w;
    expect(Math.abs(from.x - (picture.x + picture.width / 2))).toBeLessThanOrEqual(1.5);
    expect(Math.abs(from.y - (picture.y + (device.h - 24 - 24) * scale))).toBeLessThanOrEqual(1.5);
  }
});
