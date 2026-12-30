import { expect, test, type Page } from "@playwright/test";
import { readFileSync } from "node:fs";
import path from "node:path";
import { authorProject } from "./support/authored";
import { boxOf, centre, childIds, cli, nodeIn, openLogin, pick, seedShapes, zoomOf } from "./support/manipulate";
import { generateCompare } from "./support/reports";
import { cleanup, copyFixture, startServer, type RunningServer } from "./support/server";

let server: RunningServer | null = null;
let project: string | null = null;

async function start(made: string): Promise<string> {
  project = made;
  server = await startServer(made);
  return server.url;
}

async function login(page: Page): Promise<string> {
  const made = copyFixture("basic");
  seedShapes(made);
  await openLogin(page, await start(made));
  return made;
}

test.afterEach(() => {
  cleanup(server, project);
  server = null;
  project = null;
});

const selected = (page: Page, id: string) => expect(page.getByTestId(`layer-${id}`)).toHaveAttribute("aria-selected", "true");

test("a right-click on the canvas selects the layer and offers its menu, by mouse and by keyboard", async ({ page }) => {
  const made = await login(page);
  const b = centre(await boxOf(page, "b"));
  await page.mouse.click(b.x, b.y, { button: "right" });
  const menu = page.getByTestId("context-menu");
  await expect(menu).toBeVisible();
  await selected(page, "b");
  await page.keyboard.press("ArrowDown");
  await expect(page.getByTestId("menu-duplicate")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(menu).toHaveCount(0);
  await selected(page, "b");
  await page.mouse.click(b.x, b.y, { button: "right" });
  await page.getByTestId("menu-earlier").click();
  await expect.poll(() => childIds(made, "list")).toEqual(["b", "a", "c"]);
  await page.mouse.click(b.x, b.y, { button: "right" });
  await page.mouse.click(5, 300);
  await expect(menu).toHaveCount(0);
  await page.getByTestId("layer-c").click({ button: "right" });
  await page.getByTestId("menu-rename").click();
  await expect(page.getByTestId("layer-name-input")).toBeFocused();
  await page.keyboard.type("Third");
  await page.keyboard.press("Enter");
  await expect.poll(() => nodeIn(made, "c")!.name).toBe("Third");
});

test("a duplicate becomes the selection, and Escape lets go of it last", async ({ page }) => {
  const made = await login(page);
  await pick(page, "a");
  await page.keyboard.press("Control+d");
  await expect.poll(() => childIds(made, "list")).toContain("a-copy");
  await selected(page, "a-copy");
  await page.keyboard.press("r");
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("tool-select")).toHaveAttribute("aria-pressed", "true");
  await selected(page, "a-copy");
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("outline-selected")).toHaveCount(0);
});

test("a held arrow keeps moving the layer, and no step is lost", async ({ page }) => {
  const made = await login(page);
  const dot = centre(await boxOf(page, "dot"));
  await page.mouse.click(dot.x, dot.y);
  const from = nodeIn(made, "dot")!.position.x;
  for (let step = 0; step < 12; step += 1) await page.keyboard.down("ArrowRight");
  await page.keyboard.up("ArrowRight");
  await expect.poll(() => nodeIn(made, "dot")!.position.x).toBe(from + 12);
});

test("Alt measures to the parent when the pointer is on the layer itself", async ({ page }) => {
  await login(page);
  const a = centre(await boxOf(page, "a"));
  await page.mouse.click(a.x, a.y);
  await page.keyboard.down("Alt");
  await expect(page.getByTestId("spacing-line").first()).toBeVisible();
  expect(await page.getByTestId("spacing-line").evaluateAll((lines) => lines.map((line) => line.getAttribute("data-distance")))).toContain("8");
  await page.keyboard.up("Alt");
  await expect(page.getByTestId("spacing-line")).toHaveCount(0);
});

test("the zoom buttons zoom, and the percent fits the screen again", async ({ page }) => {
  await login(page);
  const fitted = await zoomOf(page);
  await page.getByTestId("zoom-in").click();
  await expect.poll(() => zoomOf(page)).toBeGreaterThan(fitted);
  await page.getByTestId("zoom-out").click();
  await page.getByTestId("zoom-out").click();
  await expect.poll(() => zoomOf(page)).toBeLessThan(fitted);
  await page.getByTestId("zoom-label").click();
  await expect.poll(() => zoomOf(page)).toBeCloseTo(fitted, 2);
});

test("a property section folds and stays folded for the next layer", async ({ page }) => {
  await login(page);
  await pick(page, "a");
  await expect(page.getByTestId("input-size.h")).toBeVisible();
  await page.getByTestId("fold-size").click();
  await expect(page.getByTestId("input-size.h")).toHaveCount(0);
  await pick(page, "b");
  await expect(page.getByTestId("props-size")).toBeVisible();
  await expect(page.getByTestId("input-size.h")).toHaveCount(0);
  await page.getByTestId("fold-size").click();
  await expect(page.getByTestId("input-size.h")).toBeVisible();
});

test("an instance opens its component, whose layers can be chosen from a list", async ({ page }) => {
  await login(page);
  await page.getByTestId("layer-email").click();
  await page.getByTestId("open-component").click();
  await expect(page).toHaveURL(/#\/component\/text-field/);
  const rows = page.getByTestId("component-layers").getByRole("treeitem");
  expect(await rows.count()).toBeGreaterThan(1);
  const name = await rows.nth(1).locator(".name").textContent();
  await rows.nth(1).click();
  await expect(rows.nth(1)).toHaveAttribute("aria-selected", "true");
  await expect(page.getByTestId("inspector")).toContainText(name!);
});

test("the status bar names the project folder", async ({ page }) => {
  const made = await login(page);
  await expect(page.getByTestId("project-folder")).toContainText(path.basename(made));
});

test("the palette plays, zooms, shows panels and changes the theme", async ({ page }) => {
  await login(page);
  const run = async (text: string) => {
    await page.keyboard.press("Control+k");
    await page.keyboard.type(text);
    await page.keyboard.press("Enter");
  };
  await run("zoom to 100%");
  await expect.poll(() => zoomOf(page)).toBe(1);
  await run("show components");
  await expect(page.getByTestId("components-panel")).toBeVisible();
  await run("editor theme: dark");
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await run("play from this screen");
  await expect(page.getByTestId("preview")).toHaveAttribute("data-screen", "login");
});

test("flows mark the start, play from any card and follow links that name a state", async ({ page }) => {
  const made = authorProject({ screens: { home: { fill: "#FFFFFF" }, detail: { fill: "#FFFFFF" }, other: { fill: "#FFFFFF" } } });
  cli(made, ["state", "add", "home", "empty"]);
  cli(made, ["state", "add", "detail", "error"]);
  cli(made, ["flow", "start", "home@empty"]);
  cli(made, ["flow", "link", "home/go", "--on", "tap", "--action", "navigate", "--to", "detail@error"]);
  const url = await start(made);
  await page.goto(url);
  await expect(page.getByTestId("state-home@empty")).toHaveAttribute("aria-selected", "true");
  await page.getByTestId("flows-button").click();
  await expect(page.getByTestId("flow-start-home")).toHaveText("start @empty");
  await expect(page.getByTestId("flow-arrow-0").locator("line")).toHaveCount(1);
  await expect(page.getByTestId("flow-arrow-0")).toContainText("@error");
  await page.getByTestId("flow-play-other").click();
  const preview = page.getByTestId("preview");
  await expect(preview).toHaveAttribute("data-screen", "other");
  await page.getByTestId("preview-exit").click();
  await page.keyboard.press("p");
  await expect(preview).toHaveAttribute("data-state", "empty");
  await page.getByTestId("preview-node-home-go").click();
  await expect(preview).toHaveAttribute("data-screen", "detail");
  await expect(preview).toHaveAttribute("data-state", "error");
  await page.getByTestId("preview-back").click();
  await expect(preview).toHaveAttribute("data-state", "empty");
});

test("the preview can be told to reduce motion, and remembers it", async ({ page }) => {
  await page.goto(await start(authorProject({ screens: { home: { fill: "#FFFFFF" } } })));
  await page.getByTestId("flows-button").click();
  await page.getByTestId("preview-button").click();
  const motion = page.getByTestId("preview-motion");
  await expect(motion).toHaveAttribute("aria-pressed", "false");
  await motion.click();
  await expect(motion).toHaveAttribute("aria-pressed", "true");
  await page.reload();
  await page.getByTestId("preview-button").click();
  await expect(motion).toHaveAttribute("aria-pressed", "true");
});

test("cards on the flow map follow the chosen mode and device", async ({ page }) => {
  await page.goto(`${await start(copyFixture("basic"))}#/flows`);
  const card = page.getByTestId("flow-card-login");
  const sum = () => card.locator("canvas").evaluate((canvas) => {
    const { width, height } = canvas as HTMLCanvasElement;
    return (canvas as HTMLCanvasElement).getContext("2d")!.getImageData(0, 0, width, height).data.reduce((total, value) => (total + value) % 1000003, 0);
  });
  await expect.poll(sum).not.toBe(0);
  const light = await sum();
  await page.keyboard.press("m");
  await expect.poll(sum).not.toBe(light);
  const width = (await card.boundingBox())!.width;
  await page.getByTestId("device-picker").selectOption("tablet-android");
  await expect.poll(async () => (await card.boundingBox())!.width).not.toBe(width);
});

test("Compare offers every report by name and date and says which picture is which", async ({ page }) => {
  const made = generateCompare();
  await page.goto(`${await start(made.project)}#/compare/${made.dir}`);
  await expect(page.getByTestId("compare-view")).toHaveAttribute("data-ready", "true");
  await expect(page.getByTestId("compare-name-mockup")).toHaveText("Mockup");
  await expect(page.getByTestId("compare-name-app")).toHaveText("App");
  const report = JSON.parse(readFileSync(path.join(made.reportDir, "report.json"), "utf8")) as { created?: string };
  const option = page.getByTestId("compare-report").locator("option");
  await expect(option).toHaveCount(1);
  await expect(option).toContainText("login");
  if (report.created) await expect(option).toContainText(/\d{4}-\d{2}-\d{2} \d{2}:\d{2}/);
  await page.getByTestId("compare-mode-heatmap").click();
  await expect(page.getByTestId("compare-name-mockup")).toHaveText("Differences");
  await expect(page.getByTestId("zoom-in")).toBeVisible();
});
