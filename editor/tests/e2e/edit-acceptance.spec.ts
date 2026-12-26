import { expect, test } from "@playwright/test";
import { readdirSync, readFileSync } from "node:fs";
import path from "node:path";
import { at, boxOf, bytesOf, centre, childIds, dragBetween, nodeIn, openLogin, pick, shot } from "./support/manipulate";
import { cleanup, copyFixture, runCli, startServer, type RunningServer } from "./support/server";
import { editCell } from "./support/tokens";

const EXPECTED = path.join(process.cwd(), "tests", "e2e", "support", "expected-edit");

let server: RunningServer | null = null;
let project: string | null = null;

test.beforeEach(async () => {
  project = copyFixture("basic");
  server = await startServer(project);
});

test.afterEach(() => {
  cleanup(server, project);
});

const linesOf = (file: string) => readFileSync(file, "utf8").replaceAll("\r\n", "\n");

function designFiles(dir: string, under = ""): string[] {
  return readdirSync(path.join(dir, under), { withFileTypes: true }).flatMap((entry) => {
    if (entry.name.startsWith(".")) return [];
    const name = under ? `${under}/${entry.name}` : entry.name;
    return entry.isDirectory() ? designFiles(dir, name) : [name];
  });
}

test("person_tweaks_without_json", async ({ page }) => {
  const design = path.join(project!, "design");
  const start = Object.fromEntries(designFiles(design).map((file) => [file, linesOf(path.join(design, file))]));
  await openLogin(page, server!.url);

  await pick(page, "title");
  await page.getByTestId("token-button-fill").click();
  await page.getByTestId("token-filter").fill("primary");
  await page.getByTestId("token-option").filter({ hasText: "color.primary" }).first().click();
  await expect.poll(() => nodeIn(project!, "title")?.fill).toBe("{color.primary}");

  await page.getByTestId("left-tab-tokens").click();
  await expect(page.getByTestId("tokens-table")).toBeVisible();
  await editCell(page, "space.md", "dark", "12");
  await expect.poll(() => linesOf(path.join(design, "tokens.json"))).toContain('"dark": 12');

  await page.getByTestId("screen-login").click();
  await expect(page.getByTestId("canvas-image")).toBeVisible();
  const email = await boxOf(page, "email");
  const password = await boxOf(page, "password");
  await dragBetween(page, centre(email), at(password, 0.5, 0.9));
  await expect.poll(() => childIds(project!, "root")).toEqual(["title", "password", "email", "spacer", "submit"]);

  const spacer = await boxOf(page, "spacer");
  await page.keyboard.press("r");
  await dragBetween(page, at(spacer, 0.2, 0.3), at(spacer, 0.7, 0.6));
  await expect.poll(() => childIds(project!, "spacer")).toEqual(["rect-1"]);

  await page.getByTestId("layer-rect-1").dblclick();
  await expect(page.getByTestId("layer-name-input")).toBeFocused();
  await page.keyboard.press("Control+a");
  await page.keyboard.type("Promo card");
  await page.keyboard.press("Enter");
  await expect.poll(() => nodeIn(project!, "rect-1")?.name).toBe("Promo card");

  const title = await boxOf(page, "title");
  await page.keyboard.press("i");
  await page.getByTestId("component-option-button").click();
  await page.mouse.click(centre(title).x, title.y - 6);
  await expect.poll(() => nodeIn(project!, "button-1")?.component).toBe("button");
  await expect(page.getByTestId("inspector-id")).toHaveText("button-1");
  const beforeLabel = bytesOf(project!);
  await page.getByTestId("input-props.label").fill("Create account");
  await page.getByTestId("input-props.label").press("Enter");
  await expect.poll(() => nodeIn(project!, "button-1")?.props?.label).toBe("Create account");

  await page.getByTestId("input-props.label").blur();
  await page.keyboard.press("Control+z");
  await expect.poll(() => bytesOf(project!).equals(beforeLabel)).toBe(true);
  await page.keyboard.press("Control+z");
  await expect.poll(() => nodeIn(project!, "button-1")).toBeNull();
  await page.keyboard.press("Control+Shift+z");
  await expect.poll(() => bytesOf(project!).equals(beforeLabel)).toBe(true);
  await expect(page.getByTestId("layer-button-1")).toBeVisible();
  await shot(page, "task-7b-acceptance.png");

  const changed = designFiles(design).filter((file) => linesOf(path.join(design, file)) !== start[file]);
  expect(changed.sort()).toEqual(designFiles(EXPECTED).sort());
  for (const file of changed) expect(linesOf(path.join(design, file)), file).toBe(linesOf(path.join(EXPECTED, file)));
  const checked = runCli(project!, ["validate", "--json"]);
  expect(checked.status, checked.stdout).toBe(0);
  expect(JSON.parse(checked.stdout)).toMatchObject({ ok: true, warnings: [] });
  await expect(page.getByTestId("status-error")).toHaveCount(0);
});
