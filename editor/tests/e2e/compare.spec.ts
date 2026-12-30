import { readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { expect, test, type Page } from "@playwright/test";
import { generateCompare, generateImport, type Generated } from "./support/reports";
import { cleanup, startServer, type RunningServer } from "./support/server";

let compare: Generated;
let imported: Generated;
let compareServer: RunningServer;
let importServer: RunningServer;

test.beforeAll(async () => {
  compare = generateCompare();
  compareServer = await startServer(compare.project);
  imported = generateImport();
  importServer = await startServer(imported.project);
});

test.afterAll(() => {
  cleanup(compareServer, compare?.project ?? null);
  cleanup(importServer, imported?.project ?? null);
});

async function cssColor(page: Page, variable: string): Promise<string> {
  return page.evaluate((name) => {
    const probe = document.createElement("span");
    probe.style.color = `var(${name})`;
    document.body.appendChild(probe);
    const value = getComputedStyle(probe).color;
    probe.remove();
    return value;
  }, variable);
}

test("finding_selects_node_on_both_images", async ({ page }) => {
  await page.goto(`${compareServer.url}#/compare/${compare.dir}`);
  await expect(page.getByTestId("compare-view")).toHaveAttribute("data-ready", "true");
  await expect(page.getByTestId("compare-summary-line")).toHaveText(
    "FAIL · 1 error · 0 warnings · match 100% (6 by id, 0 heuristic, 0 missing)",
  );
  await expect(page.getByTestId("compare-outline-mockup")).toHaveCount(0);

  const first = page.getByTestId("finding-row").first();
  const cut = await page.getByTestId("finding-row").evaluateAll((rows) => rows.filter((row) => row.scrollWidth > row.clientWidth).length);
  expect(cut).toBe(0);
  await expect(first).toContainText("position");
  await expect(first).toContainText("card");
  await first.click();

  const error = await cssColor(page, "--error");
  expect(error).toBe("rgb(242, 107, 107)");
  const mockup = page.getByTestId("compare-outline-mockup");
  const capture = page.getByTestId("compare-outline-capture");
  await expect(mockup).toBeVisible();
  await expect(capture).toBeVisible();
  for (const outline of [mockup, capture]) {
    expect(await outline.evaluate((element) => getComputedStyle(element).stroke)).toBe(error);
  }
  const density = Number(await page.getByTestId("compare-view").getAttribute("data-density"));
  expect(density).toBeGreaterThan(0);
  for (const outline of [mockup, capture]) {
    const box = await outline.evaluate((element) => ({
      x: Number(element.getAttribute("x")),
      y: Number(element.getAttribute("y")),
      w: Number(element.getAttribute("width")),
      h: Number(element.getAttribute("height")),
    }));
    expect(box.x).toBeCloseTo(24 * density, 1);
    expect(box.y).toBeCloseTo(136 * density, 1);
    expect(box.w).toBeCloseTo(300 * density, 1);
    expect(box.h).toBeCloseTo(80 * density, 1);
  }
  await expect(page.getByTestId("layer-card")).toHaveAttribute("aria-selected", "true");

  await page.getByTestId("compare-mode-overlay").click();
  const slider = page.getByTestId("compare-opacity");
  await expect(slider).toBeVisible();
  await slider.fill("80");
  await expect(page.getByTestId("compare-capture-pane")).toHaveCSS("opacity", "0.8");
  await page.getByTestId("compare-mode-heatmap").click();
  await expect(page.getByTestId("compare-outline-mockup")).toBeVisible();
});

test("status_bar_last_compare_opens_newest_report", async ({ page }) => {
  await page.goto(compareServer.url);
  await page.getByTestId("compare-summary").click();
  await expect(page.getByTestId("compare-view")).toHaveAttribute("data-ready", "true");
  expect(page.url()).toContain(`#/compare/${compare.dir}`);
});

test("missing_report_folder_is_a_message", async ({ page }) => {
  await page.goto(`${compareServer.url}#/compare/does-not-exist`);
  await expect(page.getByTestId("compare-error")).toContainText("does-not-exist");
});

test("import_row_selects_node_and_low_confidence_is_warn", async ({ page }) => {
  await page.goto(`${importServer.url}#/import/${imported.dir}`);
  await expect(page.getByTestId("import-view")).toHaveAttribute("data-ready", "true");
  await page.getByTestId("import-row-generated-sign-in").click();
  await expect(page.getByTestId("layer-sign-in")).toHaveAttribute("aria-selected", "true");
  await expect(page.getByTestId("outline-selected")).toBeVisible();
  await page.getByTestId("import-row-unmatched-banner").click();
  await expect(page.getByTestId("layer-banner")).toHaveAttribute("aria-selected", "true");
});

test("low_confidence_containers_are_outlined_in_warn", async ({ page }) => {
  const file = path.join(imported.reportDir, "report.json");
  const report = JSON.parse(readFileSync(file, "utf8"));
  report.containers[0].confidence = "low";
  report.containers[0].note = "guessed";
  writeFileSync(file, JSON.stringify(report));
  await page.goto(`${importServer.url}#/import/${imported.dir}`);
  await expect(page.getByTestId("import-view")).toHaveAttribute("data-ready", "true");
  const outline = page.getByTestId("outline-warn");
  await expect(outline).toHaveCount(1);
  expect(await outline.evaluate((element) => getComputedStyle(element).stroke)).toBe(await cssColor(page, "--warn"));
  await page.getByTestId("import-row-low-root").click();
  await expect(page.getByTestId("layer-root")).toHaveAttribute("aria-selected", "true");
});
