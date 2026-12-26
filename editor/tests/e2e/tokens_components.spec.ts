import { expect, test, type Page } from "@playwright/test";
import { existsSync, writeFileSync } from "node:fs";
import path from "node:path";
import { cleanup, copyFixture, runCli, startServer, type RunningServer } from "./support/server";
import { changedFiles, componentFile, designSnapshot, editCell, holdSocket, openTokensTab, readBytes, readJson, screenFile, selectLabelInGrid, shot, tokensFile, tokenValue } from "./support/tokens";

let server: RunningServer | null = null;
let project: string | null = null;

test.beforeEach(async () => {
  project = copyFixture("basic");
  server = await startServer(project);
});

test.afterEach(() => {
  cleanup(server, project);
  server = null;
  project = null;
});

async function undo(page: import("@playwright/test").Page): Promise<void> {
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press("Control+z");
}

test("edit_dark_mode_value writes one per-mode key and one undo restores the file", async ({ page }) => {
  await openTokensTab(page, server!.url);
  await expect(page.getByTestId("token-head-light")).toBeVisible();
  await expect(page.getByTestId("token-head-dark")).toBeVisible();
  await shot(page, "fix1-token-table");
  const before = readBytes(tokensFile(project!));
  await editCell(page, "color.primary", "dark", "#FF0000");
  await expect.poll(() => tokenValue(project!, "color.primary")).toEqual({ dark: "#FF0000", light: "#2563EB" });
  await undo(page);
  await expect.poll(() => readBytes(tokensFile(project!)).equals(before)).toBe(true);
});

test("rename_token_rewrites_references", async ({ page }) => {
  await openTokensTab(page, server!.url);
  await page.getByTestId("token-rename-space.sm").click();
  const input = page.getByTestId("token-rename-input-space.sm");
  await input.fill("space.xs");
  await input.press("Enter");
  await expect.poll(() => tokenValue(project!, "space.xs")).toBe(8);
  const button = JSON.stringify(readJson(componentFile(project!, "button")));
  expect(button).not.toContain("{space.sm}");
  expect(button).toContain("{space.xs}");
  const served = await page.evaluate(async () => JSON.stringify(await (await fetch("/api/project", { credentials: "same-origin" })).json()));
  expect(served).toContain("space.xs");
});

test("delete_referenced_token_shows_references", async ({ page }) => {
  await openTokensTab(page, server!.url);
  const before = readBytes(tokensFile(project!));
  await page.getByTestId("token-delete-radius.md").click();
  const refs = page.getByTestId("token-refs");
  await expect(refs).toBeVisible();
  await expect(refs.locator("li").first()).toBeVisible();
  expect(readBytes(tokensFile(project!)).equals(before)).toBe(true);
});

test("an invalid value is refused where the person typed it and the file does not change", async ({ page }) => {
  await openTokensTab(page, server!.url);
  const before = readBytes(tokensFile(project!));
  await editCell(page, "space.md", "light", "abc");
  await expect(page.getByTestId("token-alert-space.md-light")).toBeVisible();
  expect(readBytes(tokensFile(project!)).equals(before)).toBe(true);
});

test("keyboard only: reach a cell, edit it, Enter commits and Escape cancels", async ({ page }) => {
  await openTokensTab(page, server!.url);
  const cell = page.getByTestId("token-cell-space.md-light");
  await cell.focus();
  await page.keyboard.press("Enter");
  const input = page.getByTestId("token-input-space.md-light");
  await input.fill("20");
  await page.keyboard.press("Escape");
  await expect(input).toHaveCount(0);
  expect(tokenValue(project!, "space.md")).toBe(16);
  await expect(cell).toBeFocused();
  await page.keyboard.press("Enter");
  await page.getByTestId("token-input-space.md-light").fill("20");
  await page.keyboard.press("Enter");
  await expect.poll(() => tokenValue(project!, "space.md")).toEqual({ dark: 16, light: 20 });
});

test("adding a shadow token shows its layer count and a second layer is one undo step", async ({ page }) => {
  await openTokensTab(page, server!.url);
  await page.getByTestId("token-add-path").fill("shadow.card");
  await page.getByTestId("token-add-type").selectOption("shadow");
  await page.getByTestId("token-add-value").fill('{"color":"#00000040","offsetX":0,"offsetY":2,"blur":8,"spread":0}');
  await page.getByTestId("token-add-submit").click();
  await expect(page.getByTestId("token-layers-shadow.card-light")).toHaveText("1 layer");
  await expect.poll(() => readBytes(tokensFile(project!)).toString("utf8")).toContain('"offsetY"');
  const before = readBytes(tokensFile(project!));
  await page.getByTestId("token-add-layer-shadow.card-light").click();
  await expect(page.getByTestId("token-layers-shadow.card-light")).toHaveText("2 layers");
  await shot(page, "fix1-shadow-editor");
  await undo(page);
  await expect.poll(() => readBytes(tokensFile(project!)).equals(before)).toBe(true);
});

test("adding a token whose path exists is refused at the form", async ({ page }) => {
  await openTokensTab(page, server!.url);
  await page.getByTestId("token-add-path").fill("space.md");
  await page.getByTestId("token-add-value").fill("5");
  await page.getByTestId("token-add-type").selectOption("dimension");
  await page.getByTestId("token-add-submit").click();
  await expect(page.getByTestId("token-add-alert")).toContainText("already exists");
});

test("an agent's CLI token set updates the open table cell", async ({ page }) => {
  await openTokensTab(page, server!.url);
  const result = runCli(project!, ["token", "set", "space.md", "18"]);
  expect(result.status, result.stderr).toBe(0);
  await expect(page.getByTestId("token-cell-space.md-light")).toContainText("18");
});

test("component_variant_grid_renders with the base selected and Properties on the right", async ({ page }) => {
  await page.goto(`${server!.url}#/screen/login`);
  await expect(page.getByTestId("canvas-image")).toBeVisible();
  await page.getByTestId("left-tab-components").click();
  await expect(page.getByTestId("component-card-button")).toContainText("3 variants");
  await page.getByTestId("component-card-button").click();
  await expect(page.getByTestId("component-canvas-image")).toBeVisible();
  await expect(page.getByTestId("variant-label-0")).toBeVisible();
  await expect(page.getByTestId("component-inspector")).toBeVisible();
  await expect(page.getByTestId("properties")).toBeVisible();
  await shot(page, "fix1-component-grid");
});

test("the nine variant labels tell the cells apart, none is cut, and the cell carries the whole text", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(`${server!.url}#/component/button`);
  await expect(page.getByTestId("variant-label-8")).toBeVisible();
  await page.waitForTimeout(600);
  const shown = await page.evaluate(() =>
    [...document.querySelectorAll<HTMLElement>('[data-testid^="variant-label-"]')].map((element) => {
      const lines = [...element.querySelectorAll<HTMLElement>(".variant-label-line")];
      const own = element.getBoundingClientRect();
      const cells = [...document.querySelectorAll<HTMLElement>('[data-testid^="variant-cell-"]')];
      return {
        text: lines.map((line) => line.textContent ?? "").join(", "),
        cutAcross: lines.some((line) => line.scrollWidth > line.clientWidth + 1) || element.scrollWidth > element.clientWidth + 1,
        cutDown: element.scrollHeight > element.clientHeight + 1,
        coversACell: cells.some((cell) => {
          const other = cell.getBoundingClientRect();
          return own.left < other.right - 1 && own.right > other.left + 1 && own.top < other.bottom - 1 && own.bottom > other.top + 1;
        }),
      };
    }),
  );
  expect(shown).toHaveLength(9);
  expect(new Set(shown.map((entry) => entry.text)).size).toBe(9);
  expect(shown.filter((entry) => entry.cutAcross || entry.cutDown || entry.coversACell)).toEqual([]);
  const cell = page.getByTestId("variant-cell-1");
  await expect(cell).toHaveAttribute("aria-label", shown[1].text);
  await expect(cell).toHaveAttribute("title", shown[1].text);
  await cell.focus();
  await expect(cell).toBeFocused();
  await shot(page, "fix2-component-grid");
  process.stdout.write(`labels: ${JSON.stringify(shown.map((entry) => entry.text))}\n`);
});

async function spaceDrag(page: Page): Promise<{ x: number; y: number }> {
  const stage = page.getByTestId("component-canvas-stage");
  const before = (await stage.boundingBox())!;
  const view = (await page.getByTestId("component-canvas-viewport").boundingBox())!;
  const x = view.x + view.width / 2;
  const y = view.y + view.height - 40;
  await page.mouse.move(x, y);
  await page.keyboard.down(" ");
  await page.mouse.down();
  await page.mouse.move(x + 60, y - 30, { steps: 4 });
  await page.mouse.up();
  await page.keyboard.up(" ");
  const after = (await stage.boundingBox())!;
  return { x: Math.round(after.x - before.x), y: Math.round(after.y - before.y) };
}

async function clickCell(page: Page, index: number): Promise<void> {
  const box = (await page.getByTestId(`variant-cell-${index}`).boundingBox())!;
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
}

test("Space plus drag still pans the component grid after a click on a variant cell", async ({ page }) => {
  await page.goto(`${server!.url}#/component/button`);
  await expect(page.getByTestId("variant-label-8")).toBeVisible();
  await page.waitForTimeout(600);
  await clickCell(page, 1);
  expect(await spaceDrag(page)).toEqual({ x: 60, y: -30 });
  await page.getByTestId("variant-cell-2").focus();
  await clickCell(page, 0);
  expect(await spaceDrag(page)).toEqual({ x: 60, y: -30 });
  await page.getByTestId("input-opacity").focus();
  await clickCell(page, 3);
  expect(await spaceDrag(page)).toEqual({ x: 60, y: -30 });
});

test("a variant cell is reached with the keyboard and Enter selects it", async ({ page }) => {
  await page.goto(`${server!.url}#/component/button`);
  await expect(page.getByTestId("variant-label-8")).toBeVisible();
  await page.waitForTimeout(600);
  await page.getByTestId("variant-cell-0").focus();
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  const cell = page.getByTestId("variant-cell-2");
  await expect(cell).toBeFocused();
  await page.keyboard.press("Enter");
  const wanted = (await cell.boundingBox())!;
  await expect
    .poll(async () => {
      const outline = await page.getByTestId("outline-selected").boundingBox();
      return outline ? Math.abs(outline.x - wanted.x) < 3 && Math.abs(outline.y - wanted.y) < 3 : false;
    })
    .toBe(true);
});

test("each cell is drawn on the surface colour of the mode, as the CLI draws a screen", async ({ page }) => {
  await page.goto(`${server!.url}#/component/button`);
  await expect(page.getByTestId("variant-label-0")).toBeVisible();
  await page.waitForTimeout(600);
  const corner = () =>
    page.evaluate(() => {
      const canvas = document.querySelector<HTMLCanvasElement>('[data-testid="component-canvas-image"]')!;
      return [...canvas.getContext("2d")!.getImageData(1, 1, 1, 1).data];
    });
  expect(await corner()).toEqual([255, 255, 255, 255]);
  await page.getByTestId("component-mode-toggle").click();
  await expect.poll(corner).toEqual([11, 18, 32, 255]);
});

test("an undo that removes the viewed component ends on a screen and says why", async ({ page }) => {
  await page.goto(`${server!.url}#/screen/login`);
  await expect(page.getByTestId("canvas-image")).toBeVisible();
  await page.getByTestId("left-tab-components").click();
  await page.getByTestId("component-new").click();
  await expect(page.getByTestId("component-inspector")).toBeVisible();
  await page.waitForTimeout(800);
  await undo(page);
  await expect(page).toHaveURL(/#\/screen\//);
  await page.waitForTimeout(1200);
  await expect(page.getByTestId("statusbar")).toContainText("Component new-component no longer exists, so the screen is shown.");
});

test("an undo that removes a component the person just edited still ends on a screen and says why", async ({ page }) => {
  await page.goto(`${server!.url}#/screen/login`);
  await expect(page.getByTestId("canvas-image")).toBeVisible();
  await page.getByTestId("left-tab-components").click();
  await page.getByTestId("component-new").click();
  await expect(page.getByTestId("component-inspector")).toBeVisible();
  await expect(page).toHaveURL(/#\/component\/new-component/);
  const field = page.getByTestId("input-opacity");
  await field.fill("0.5");
  await field.press("Enter");
  await expect.poll(() => readJson(componentFile(project!, "new-component")).base.opacity).toBe(0.5);
  await undo(page);
  await expect.poll(() => readJson(componentFile(project!, "new-component")).base.opacity).toBeUndefined();
  await undo(page);
  await expect.poll(() => existsSync(componentFile(project!, "new-component"))).toBe(false);
  await expect(page).toHaveURL(/#\/screen\//, { timeout: 8000 });
  await page.waitForTimeout(1000);
  await expect(page.getByTestId("statusbar")).toContainText("Component new-component no longer exists, so the screen is shown.");
});

test("edit_component_base_radius reset writes one component.set at the base path and one undo restores it", async ({ page }) => {
  await page.goto(`${server!.url}#/component/button`);
  await expect(page.getByTestId("properties")).toBeVisible();
  const before = readBytes(componentFile(project!, "button"));
  await page.getByTestId("reset-radius").click();
  await expect.poll(() => readJson(componentFile(project!, "button")).base.radius).toBeUndefined();
  await undo(page);
  await expect.poll(() => readBytes(componentFile(project!, "button")).equals(before)).toBe(true);
});

test("a new component from the selected node leaves an instance with the same id and validates", async ({ page }) => {
  await page.goto(`${server!.url}#/screen/login`);
  await expect(page.getByTestId("canvas-image")).toBeVisible();
  await page.getByTestId("layer-title").click();
  await page.getByTestId("left-tab-components").click();
  await page.getByTestId("component-new-from-selection").click();
  await expect(page.getByTestId("component-inspector")).toBeVisible();
  const find = (node: any, id: string): any => (node?.id === id ? node : (node?.children ?? []).map((child: any) => find(child, id)).find(Boolean));
  const after = find(readJson(screenFile(project!, "login")).root, "title");
  expect(after).toMatchObject({ id: "title", type: "instance", component: "title" });
  expect(readJson(componentFile(project!, "title")).id).toBe("title");
  const result = runCli(project!, ["validate"]);
  expect(result.status, result.stdout + result.stderr).toBe(0);
});

test("new component creates an empty component and opens it", async ({ page }) => {
  await page.goto(`${server!.url}#/screen/login`);
  await expect(page.getByTestId("canvas-image")).toBeVisible();
  await page.getByTestId("left-tab-components").click();
  await page.getByTestId("component-new").click();
  await expect(page.getByTestId("component-inspector")).toBeVisible();
  expect(readJson(componentFile(project!, "new-component")).id).toBe("new-component");
});

const CHIP = {
  schema: "protodactyl/1",
  id: "chip",
  base: { id: "chip", type: "frame", size: { w: 120, h: 40 }, fill: "#336699", radius: 8, children: [{ id: "chip-label", type: "text", text: "Chip" }] },
};

function addChip(): void {
  const file = path.join(project!, "chip.json");
  writeFileSync(file, JSON.stringify(CHIP));
  const result = runCli(project!, ["component", "add", file]);
  expect(result.status, result.stderr).toBe(0);
}

test("a value edit of a component node writes the component file and no screen file", async ({ page }) => {
  await page.goto(`${server!.url}#/component/button`);
  await expect(page.getByTestId("properties")).toBeVisible();
  const before = designSnapshot(project!);
  const field = page.getByTestId("input-opacity");
  await field.fill("0.5");
  await field.press("Enter");
  await expect.poll(() => readJson(componentFile(project!, "button")).base.opacity).toBe(0.5);
  const after = designSnapshot(project!);
  expect(changedFiles(before, after)).toEqual(["design/components/button.json"]);
  const was = readJson(componentFile(project!, "button"));
  expect(was.base.id).toBe("button");
  await undo(page);
  await expect.poll(() => changedFiles(before, designSnapshot(project!))).toEqual([]);
});

test("a plain radius value is written once the token is detached, and one undo restores each step", async ({ page }) => {
  await page.goto(`${server!.url}#/component/button`);
  await expect(page.getByTestId("properties")).toBeVisible();
  const original = designSnapshot(project!);
  await page.getByTestId("token-button-radius").click();
  await page.getByTestId("token-detach").click();
  await expect.poll(() => readJson(componentFile(project!, "button")).base.radius).toBe(12);
  const field = page.getByTestId("input-radius");
  await field.fill("20");
  await field.press("Enter");
  await expect.poll(() => readJson(componentFile(project!, "button")).base.radius).toBe(20);
  expect(changedFiles(original, designSnapshot(project!))).toEqual(["design/components/button.json"]);
  await undo(page);
  await expect.poll(() => readJson(componentFile(project!, "button")).base.radius).toBe(12);
  await undo(page);
  await expect.poll(() => changedFiles(original, designSnapshot(project!))).toEqual([]);
});

test("an agent inserting a sibling before the edited node does not misdirect the person's edit", async ({ page }) => {
  const hold = await holdSocket(page);
  await page.goto(`${server!.url}#/component/button`);
  await selectLabelInGrid(page);
  await expect(page.getByTestId("input-opacity")).toBeVisible();
  const file = readJson(componentFile(project!, "button"));
  const index = file.base.children.findIndex((child: { id: string }) => child.id === "label");
  expect(index).toBeGreaterThanOrEqual(0);
  hold.block();
  const kids = [{ id: "agent-sibling", type: "rect", size: { w: 10, h: 10 }, fill: "#FF0000" }, ...file.base.children];
  const agent = runCli(project!, ["component", "set", "button", `base.children=${JSON.stringify(kids)}`]);
  expect(agent.status, agent.stderr).toBe(0);
  const field = page.getByTestId("input-opacity");
  await field.fill("0.5");
  await field.press("Enter");
  await expect
    .poll(() => {
      const children = readJson(componentFile(project!, "button")).base.children;
      return children.find((child: { id: string }) => child.id === "label")?.opacity;
    })
    .toBe(0.5);
  const children = readJson(componentFile(project!, "button")).base.children;
  expect(children[0].id).toBe("agent-sibling");
  expect(children[0].opacity).toBeUndefined();
  expect(children.filter((child: { opacity?: number }) => child.opacity === 0.5)).toHaveLength(1);
});

test("a refused edit of a component the agent deleted shows the sentence in the panel the person was editing", async ({ page }) => {
  addChip();
  const hold = await holdSocket(page);
  await page.goto(`${server!.url}#/component/chip`);
  await expect(page.getByTestId("input-radius")).toBeVisible();
  await page.waitForLoadState("networkidle");
  hold.block();
  const removed = runCli(project!, ["component", "rm", "chip"]);
  expect(removed.status, removed.stderr).toBe(0);
  const field = page.getByTestId("input-radius");
  await field.fill("20");
  await field.press("Enter");
  await expect(page.getByTestId("error-radius")).toContainText("Changed by another writer. Your edit was not applied.");
  await expect(page.getByTestId("component-missing")).toContainText("Component chip was not found.");
  expect(existsSync(componentFile(project!, "chip"))).toBe(false);
});

test("a refused edit of a node the agent removed keeps the node in the panel with the sentence", async ({ page }) => {
  const hold = await holdSocket(page);
  await page.goto(`${server!.url}#/component/button`);
  await selectLabelInGrid(page);
  await expect(page.getByTestId("input-opacity")).toBeVisible();
  hold.block();
  const agent = runCli(project!, ["component", "set", "button", "base.children=[]"]);
  expect(agent.status, agent.stderr).toBe(0);
  const field = page.getByTestId("input-opacity");
  await field.fill("0.5");
  await field.press("Enter");
  await expect(page.getByTestId("error-opacity")).toContainText("Changed by another writer. Your edit was not applied.");
  await expect(page.getByTestId("component-node-id")).toHaveText("label");
  expect(readJson(componentFile(project!, "button")).base.children ?? []).toEqual([]);
});

test("a node that is hidden stays editable and Visible can be turned back on", async ({ page }) => {
  await page.goto(`${server!.url}#/component/button`);
  await selectLabelInGrid(page);
  const original = readBytes(componentFile(project!, "button"));
  await page.getByTestId("check-visible").uncheck();
  await expect.poll(() => readJson(componentFile(project!, "button")).base.children.find((child: { id: string }) => child.id === "label").visible).toBe(false);
  await expect(page.getByTestId("properties")).toBeVisible();
  await expect(page.getByTestId("check-visible")).not.toBeChecked();
  await page.getByTestId("check-visible").check();
  await expect.poll(() => readJson(componentFile(project!, "button")).base.children.find((child: { id: string }) => child.id === "label").visible).toBe(true);
  await page.getByTestId("reset-visible").click();
  await expect.poll(() => readBytes(componentFile(project!, "button")).equals(original)).toBe(true);
});

test("a token cell edit after an agent renamed the token is refused under the cell and writes nothing", async ({ page }) => {
  const hold = await holdSocket(page);
  await openTokensTab(page, server!.url);
  hold.block();
  const renamed = runCli(project!, ["token", "rename", "space.sm", "space.xs"]);
  expect(renamed.status, renamed.stderr).toBe(0);
  const after = readBytes(tokensFile(project!));
  await editCell(page, "space.sm", "light", "10");
  await expect(page.getByTestId("token-alert-space.xs-light")).toContainText("Changed by another writer. Your edit was not applied.");
  await expect(page.getByTestId("token-row-space.sm")).toHaveCount(0);
  expect(readBytes(tokensFile(project!)).equals(after)).toBe(true);
  const valid = runCli(project!, ["validate"]);
  expect(valid.stdout + valid.stderr).not.toContain("MISSING_MODE_VALUE");
  expect(tokenValue(project!, "space.sm")).toBeUndefined();
});

test("a token cell edit after an agent deleted the token is refused under the cell and writes nothing", async ({ page }) => {
  const added = runCli(project!, ["token", "set", "misc.temp", "7", "--type", "dimension"]);
  expect(added.status, added.stderr).toBe(0);
  const hold = await holdSocket(page);
  await openTokensTab(page, server!.url);
  await expect(page.getByTestId("token-cell-misc.temp-light")).toBeVisible();
  hold.block();
  const removed = runCli(project!, ["token", "rm", "misc.temp"]);
  expect(removed.status, removed.stderr).toBe(0);
  const after = readBytes(tokensFile(project!));
  await editCell(page, "misc.temp", "light", "9");
  await expect(page.getByTestId("token-table-alert")).toContainText("Changed by another writer. Your edit was not applied.");
  await expect(page.getByTestId("token-row-misc.temp")).toHaveCount(0);
  expect(readBytes(tokensFile(project!)).equals(after)).toBe(true);
  const valid = runCli(project!, ["validate"]);
  expect(valid.stdout + valid.stderr).not.toContain("MISSING_MODE_VALUE");
});

test("an agent's change to the other mode survives the person's edit of this one", async ({ page }) => {
  const hold = await holdSocket(page);
  await openTokensTab(page, server!.url);
  hold.block();
  const agent = runCli(project!, ["token", "set", "color.primary", "#00FF00", "--mode", "light"]);
  expect(agent.status, agent.stderr).toBe(0);
  await editCell(page, "color.primary", "dark", "#112233");
  await expect.poll(() => tokenValue(project!, "color.primary")).toEqual({ dark: "#112233", light: "#00FF00" });
});

test("a refusal naming what still uses a node speaks to a person", async ({ page }) => {
  await page.goto(`${server!.url}#/screen/login`);
  await expect(page.getByTestId("canvas-image")).toBeVisible();
  await page.getByTestId("layer-submit").click();
  await page.getByTestId("left-tab-components").click();
  const before = designSnapshot(project!);
  await page.getByTestId("component-new-from-selection").click();
  const alert = page.getByTestId("components-alert");
  await expect(alert).toContainText('The node "submit" is still used');
  await expect(alert).not.toContainText("cascade");
  await expect(alert).not.toContainText("--");
  await expect(alert.locator("li .ref-words").first()).toContainText("Flow link");
  await expect(alert.locator("li .ref-words").filter({ hasText: 'Screen login, state "loading": override 1' })).toHaveCount(1);
  await expect(alert.locator("li .ref-words").filter({ hasText: "Screen login: annotation 1" })).toHaveCount(1);
  await expect(alert.locator("li .ref-file").filter({ hasText: "screens/login.json" })).toHaveCount(2);
  await expect(alert).toContainText("Open the place listed");
  expect(changedFiles(before, designSnapshot(project!))).toEqual([]);
});

const GESTURES: { name: string; setup?: () => void; hash: string; act: (page: Page) => Promise<void>; touches: string[] }[] = [
  {
    name: "token add",
    hash: "#/tokens",
    act: async (page) => {
      await page.getByTestId("token-add-path").fill("space.xl");
      await page.getByTestId("token-add-type").selectOption("dimension");
      await page.getByTestId("token-add-value").fill("32");
      await page.getByTestId("token-add-submit").click();
    },
    touches: ["design/tokens.json"],
  },
  {
    name: "token change",
    hash: "#/tokens",
    act: async (page) => editCell(page, "space.md", "light", "20"),
    touches: ["design/tokens.json"],
  },
  {
    name: "token rename",
    hash: "#/tokens",
    act: async (page) => {
      await page.getByTestId("token-rename-space.sm").click();
      const input = page.getByTestId("token-rename-input-space.sm");
      await input.fill("space.xs");
      await input.press("Enter");
    },
    touches: ["design/tokens.json", "design/components/button.json"],
  },
  {
    name: "token delete",
    setup: () => {
      const added = runCli(project!, ["token", "set", "misc.temp", "7", "--type", "dimension"]);
      expect(added.status, added.stderr).toBe(0);
    },
    hash: "#/tokens",
    act: async (page) => {
      await page.getByTestId("token-delete-misc.temp").click();
    },
    touches: ["design/tokens.json"],
  },
  {
    name: "component new",
    hash: "#/screen/login",
    act: async (page) => {
      await page.getByTestId("left-tab-components").click();
      await page.getByTestId("component-new").click();
    },
    touches: ["design/components/new-component.json"],
  },
  {
    name: "component remove",
    setup: () => addChip(),
    hash: "#/component/chip",
    act: async (page) => {
      await page.getByTestId("component-remove").click();
    },
    touches: ["design/components/chip.json"],
  },
  {
    name: "variant add",
    hash: "#/component/button",
    act: async (page) => {
      await page.getByTestId("variant-add-name").fill("size");
      await page.getByTestId("variant-add-values").fill("s, l");
      await page.getByTestId("variant-add-submit").click();
    },
    touches: ["design/components/button.json"],
  },
  {
    name: "variant remove",
    setup: () => {
      const added = runCli(project!, ["component", "set", "button", 'variants.tmp=["a","b"]']);
      expect(added.status, added.stderr).toBe(0);
    },
    hash: "#/component/button",
    act: async (page) => {
      await page.getByTestId("variant-remove-tmp").click();
    },
    touches: ["design/components/button.json"],
  },
  {
    name: "prop add",
    hash: "#/component/button",
    act: async (page) => {
      await page.getByTestId("prop-add-name").fill("count");
      await page.getByTestId("prop-add-type").selectOption("number");
      await page.getByTestId("prop-add-default").fill("3");
      await page.getByTestId("prop-add-submit").click();
    },
    touches: ["design/components/button.json"],
  },
  {
    name: "prop remove",
    setup: () => {
      const added = runCli(project!, ["component", "set", "button", 'props.extra={"type":"text","default":"x"}']);
      expect(added.status, added.stderr).toBe(0);
    },
    hash: "#/component/button",
    act: async (page) => {
      await page.getByTestId("prop-remove-extra").click();
    },
    touches: ["design/components/button.json"],
  },
  {
    name: "component node edit",
    hash: "#/component/button",
    act: async (page) => {
      const field = page.getByTestId("input-opacity");
      await field.fill("0.5");
      await field.press("Enter");
    },
    touches: ["design/components/button.json"],
  },
  {
    name: "new from selection",
    hash: "#/screen/login",
    act: async (page) => {
      await page.getByTestId("layer-title").click();
      await page.getByTestId("left-tab-components").click();
      await page.getByTestId("component-new-from-selection").click();
    },
    touches: ["design/components/title.json", "design/screens/login.json"],
  },
];

for (const gesture of GESTURES) {
  test(`one undo restores every file the ${gesture.name} gesture touched, byte for byte`, async ({ page }) => {
    gesture.setup?.();
    await page.goto(`${server!.url}${gesture.hash}`);
    await expect(page.getByTestId("canvas")).toBeVisible();
    await page.waitForTimeout(800);
    const before = designSnapshot(project!);
    await gesture.act(page);
    await expect.poll(() => changedFiles(before, designSnapshot(project!)).length > 0).toBe(true);
    const touched = changedFiles(before, designSnapshot(project!));
    expect(touched).toEqual(expect.arrayContaining(gesture.touches));
    await undo(page);
    await expect.poll(() => changedFiles(before, designSnapshot(project!))).toEqual([]);
  });
}
