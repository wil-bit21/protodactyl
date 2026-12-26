import { readFileSync } from "node:fs";
import path from "node:path";
import { expect, test, type Page } from "@playwright/test";
import { runCommand, sameDesign } from "./support/palette";
import { cleanup, copyFixture, runCli, startServer, type RunningServer } from "./support/server";

type Raw = Record<string, any>;

let server: RunningServer | null = null;
let project: string | null = null;
let twin: string | null = null;

test.afterEach(() => {
  cleanup(server, project);
  if (twin) cleanup(null, twin);
  server = null;
  project = null;
  twin = null;
});

async function begin(fixture: string): Promise<void> {
  project = copyFixture(fixture);
  server = await startServer(project);
}

function cli(root: string, args: string[]): void {
  const result = runCli(root, args);
  expect(result.status, result.stderr).toBe(0);
}

function bytesOf(root: string, screen: string): string {
  return readFileSync(path.join(root, "design", "screens", `${screen}.json`), "utf8");
}

function nodeOf(screen: string, id: string): Raw {
  const find = (node: Raw): Raw | undefined => (node.id === id ? node : (node.children ?? []).map(find).find(Boolean));
  return find(JSON.parse(bytesOf(project!, screen)).root)!;
}

const overridesOf = (screen: string, state: string): Raw[] => JSON.parse(bytesOf(project!, screen)).states?.[state]?.overrides ?? [];

async function open(page: Page, address: string): Promise<void> {
  await page.goto(`${server!.url}#/screen/${address}`);
  await expect(page.getByTestId("canvas-image")).toBeVisible();
  await expect(page.getByTestId("live-indicator")).toContainText("live");
}

async function agentThenClick(page: Page, set: Raw, testid: string): Promise<void> {
  const status = await page.evaluate(
    async ({ set, testid }) => {
      const reply = await fetch("/api/ops", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ ops: [{ op: "node.set", screen: "m11-photo-feed", id: "dish-ramen", set }], expectRev: null, label: "agent write" }),
      });
      (document.querySelector(`[data-testid="${testid}"]`) as HTMLElement).click();
      return reply.status;
    },
    { set, testid },
  );
  expect(status).toBe(200);
}

async function openPicker(page: Page): Promise<void> {
  await page.getByTestId("pick-photo-src").click();
  await expect(page.getByTestId("photo-tile-food-05")).toBeVisible();
}

test.describe("a photo beside an agent's write", () => {
  test.beforeEach(async ({ page }) => {
    await begin("photos");
    cli(project!, ["node", "set", "m11-photo-feed/dish-ramen", "src=photo:food-04"]);
    await open(page, "m11-photo-feed");
    await page.getByTestId("layer-dish-ramen").click();
  });

  test("a photo picked right after an agent changed another field keeps both", async ({ page }) => {
    await openPicker(page);
    await agentThenClick(page, { name: "Bowl" }, "photo-tile-food-05");
    await expect.poll(() => nodeOf("m11-photo-feed", "dish-ramen").src).toBe("photo:food-05");
    expect(nodeOf("m11-photo-feed", "dish-ramen").name).toBe("Bowl");
    await expect(page.getByTestId("status-error")).toHaveCount(0);
  });

  test("a photo an agent takes back at once is shown as taken back, and the next pick stands", async ({ page }) => {
    await openPicker(page);
    await page.getByTestId("photo-tile-food-05").click();
    await expect.poll(() => nodeOf("m11-photo-feed", "dish-ramen").src).toBe("photo:food-05");
    cli(project!, ["node", "set", "m11-photo-feed/dish-ramen", "src=photo:food-04"]);
    await expect(page.getByTestId("source-photo-src")).toContainText("Tacos on a metal tray");
    await openPicker(page);
    await page.getByTestId("photo-tile-food-05").click();
    await expect.poll(() => nodeOf("m11-photo-feed", "dish-ramen").src).toBe("photo:food-05");
    await expect(page.getByTestId("source-photo-src")).toContainText("photo:food-05");
    await expect(page.getByTestId("status-error")).toHaveCount(0);
  });

  test("a second pick straight after the first is not taken for another writer's change", async ({ page }) => {
    await openPicker(page);
    await page.evaluate(async () => {
      const button = (id: string) => document.querySelector(`[data-testid="${id}"]`) as HTMLElement | null;
      const answered = new Promise<void>((resolve) => {
        const original = window.fetch;
        window.fetch = async (...args) => {
          const reply = await original(...args);
          if (String(args[0]).startsWith("/api/ops")) setTimeout(resolve, 0);
          return reply;
        };
      });
      button("photo-tile-food-05")!.click();
      await answered;
      button("pick-photo-src")!.click();
    });
    await page.getByTestId("photo-tile-food-06").click();
    await expect.poll(() => nodeOf("m11-photo-feed", "dish-ramen").src).toBe("photo:food-06");
    await expect(page.getByTestId("status-error")).toHaveCount(0);
  });

  test("a photo picked right after an agent changed the same photo is refused with a message", async ({ page }) => {
    await openPicker(page);
    await agentThenClick(page, { src: "photo:food-06" }, "photo-tile-food-05");
    await expect(page.getByTestId("status-error")).toBeVisible();
    expect(nodeOf("m11-photo-feed", "dish-ramen").src).toBe("photo:food-06");
    await expect(page.getByTestId("source-photo-src")).toContainText("photo:food-06");
  });
});

test.describe("Escape in what Insert opens", () => {
  test("closes the photo picker alone, then the problems list, and keeps the tool", async ({ page }) => {
    await begin("photos");
    await open(page, "m11-photo-feed");
    await page.getByTestId("tool-rect").click();
    await expect(page.getByTestId("tool-rect")).toHaveAttribute("aria-pressed", "true");
    await page.getByTestId("insert-button").click();
    await expect(page.getByTestId("insert-menu")).toBeFocused();
    await page.getByTestId("insert-photo").click();
    await expect(page.getByTestId("photo-picker")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByTestId("photo-picker")).toHaveCount(0);
    await expect(page.getByTestId("insert-button")).toBeFocused();
    await expect(page.getByTestId("tool-rect")).toHaveAttribute("aria-pressed", "true");
    await page.getByTestId("problems-toggle").click();
    await expect(page.getByTestId("problems-list")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByTestId("problems-list")).toHaveCount(0);
    await expect(page.getByTestId("tool-rect")).toHaveAttribute("aria-pressed", "true");
  });

  test("closes the snippet form alone and keeps the tool, and so does Escape in the menu after Back", async ({ page }) => {
    await begin("photos");
    await open(page, "m11-photo-feed");
    await page.getByTestId("tool-rect").click();
    await page.getByTestId("insert-button").click();
    await page.getByTestId("snippet-options-tab-bar").click();
    await expect(page.getByTestId("snippet-form")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByTestId("snippet-form")).toHaveCount(0);
    await expect(page.getByTestId("insert-menu")).toHaveCount(0);
    await expect(page.getByTestId("insert-button")).toBeFocused();
    await expect(page.getByTestId("tool-rect")).toHaveAttribute("aria-pressed", "true");
    await page.getByTestId("insert-button").click();
    await page.getByTestId("snippet-options-tab-bar").click();
    await page.getByTestId("snippet-form-back").click();
    await expect(page.getByTestId("snippet-options-tab-bar")).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(page.getByTestId("insert-menu")).toHaveCount(0);
    await expect(page.getByTestId("insert-button")).toBeFocused();
    await expect(page.getByTestId("tool-rect")).toHaveAttribute("aria-pressed", "true");
  });
});

test.describe("states and platforms", () => {
  test("a field with a value per platform is edited in a state as one entry, like the CLI does", async ({ page }) => {
    await begin("adaptive");
    twin = copyFixture("adaptive");
    for (const root of [project!, twin]) cli(root, ["state", "override", "m11-adaptive", "busy", "app-bar-leading", "opacity=0.9"]);
    await open(page, "m11-adaptive@busy");
    await page.getByTestId("layer-app-bar-leading").click();
    await expect(page.getByTestId("properties-platform-set")).toContainText("size.h 48");
    await expect(page.getByTestId("input-platformSet.android.size.h")).toHaveCount(0);
    for (const value of ["50", "60"]) {
      await page.getByTestId("input-size.h").fill(value);
      await page.getByTestId("input-size.h").press("Enter");
      await expect.poll(() => overridesOf("m11-adaptive", "busy").at(-1)?.set["size.h"]).toBe(Number(value));
      cli(twin, ["state", "override", "m11-adaptive", "busy", "app-bar-leading", `size.h=${value}`]);
    }
    expect(overridesOf("m11-adaptive", "busy")).toEqual([{ target: "app-bar-leading", set: { opacity: 0.9, "size.h": 60 } }]);
    expect(nodeOf("m11-adaptive", "app-bar-leading").platformSet.android["size.h"]).toBe(48);
    expect(bytesOf(project!, "m11-adaptive")).toBe(bytesOf(twin, "m11-adaptive"));
  });

  test("a layer of one platform that the base hides keeps its badge in the base and in a state, and is shown there", async ({ page }) => {
    await begin("adaptive");
    cli(project!, ["node", "set", "m11-adaptive/row-1-chevron", "visible=false"]);
    cli(project!, ["node", "set", "m11-adaptive/chip-row-chip-1-tint", "visible=false"]);
    cli(project!, ["state", "override", "m11-adaptive", "busy", "app-bar-leading", "opacity=0.9"]);
    for (const address of ["m11-adaptive", "m11-adaptive@busy"]) {
      await open(page, address);
      await expect(page.getByTestId("layer-row-1-chevron")).toHaveClass(/layer-hidden/);
      await expect(page.getByTestId("layer-platform-row-1-chevron")).toHaveText("iOS");
      await expect(page.getByTestId("layer-chip-row-chip-1-tint")).toHaveCount(0);
      await expect(page.getByTestId("layers-platform-hidden")).toHaveText("12 nodes for Android are hidden on this device");
    }
    await expect(page.getByTestId("state-picker")).toHaveValue("busy");
    await page.getByTestId("layer-eye-row-1-chevron").click();
    await expect(page.getByTestId("layer-row-1-chevron")).not.toHaveClass(/layer-hidden/);
    await expect(page.getByTestId("layer-platform-row-1-chevron")).toHaveText("iOS");
    await expect.poll(() => overridesOf("m11-adaptive", "busy")).toContainEqual({ target: "row-1-chevron", set: { visible: true } });
    expect(nodeOf("m11-adaptive", "row-1-chevron").visible).toBe(false);
  });
});

test("the first link made in Properties sets the start screen as the CLI does, and undo takes both back", async ({ page }) => {
  await begin("photos");
  twin = copyFixture("photos");
  for (const root of [project!, twin]) cli(root, ["screen", "add", "detail", "--name", "Detail"]);
  cli(twin, ["flow", "link", "m11-photo-feed/dish-ramen", "--on", "tap", "--action", "navigate", "--to", "detail"]);
  await open(page, "m11-photo-feed");
  await page.getByTestId("layer-dish-ramen").click();
  await page.getByTestId("interaction-to").selectOption("detail");
  await page.getByTestId("interaction-apply").click();
  await expect.poll(() => sameDesign(project!, twin!)).toEqual({ equal: true, differing: [] });
  await page.getByTestId("layer-dish-ramen").click();
  await page.keyboard.press("Control+z");
  await expect.poll(() => JSON.parse(readFileSync(path.join(project!, "design", "flows.json"), "utf8"))).toEqual({ schema: "protodactyl/1", links: [] });
});

test("the first flow link from the palette sets the start screen as the CLI does, a second one leaves it", async ({ page }) => {
  await begin("photos");
  twin = copyFixture("photos");
  for (const root of [project!, twin]) cli(root, ["screen", "add", "detail", "--name", "Detail"]);
  await open(page, "m11-photo-feed");
  for (const [from, to] of [["m11-photo-feed/dish-ramen", "detail"], ["detail/root", "m11-photo-feed"]]) {
    await runCommand(page, "flow link", { from, on: "tap", action: "navigate", to });
    cli(twin, ["flow", "link", from, "--on", "tap", "--action", "navigate", "--to", to]);
    await expect.poll(() => sameDesign(project!, twin!)).toEqual({ equal: true, differing: [] });
  }
});
