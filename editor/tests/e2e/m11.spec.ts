import { readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { inflateSync } from "node:zlib";
import { expect, test, type Page } from "@playwright/test";
import { cleanup, copyFixture, repoRoot, runCli, startServer, type RunningServer } from "./support/server";
import { withoutFrame } from "./support/manipulate";

type Raw = Record<string, any>;

const shots = process.env.PROTODACTYL_E2E_SHOTS;

async function shot(page: Page, name: string): Promise<void> {
  if (shots) await page.screenshot({ path: path.join(shots, `${name}.png`) });
}

function screenFile(project: string, screen: string): string {
  return path.join(project, "design", "screens", `${screen}.json`);
}

function readScreen(project: string, screen: string): Raw {
  return JSON.parse(readFileSync(screenFile(project, screen), "utf8"));
}

function find(node: Raw, match: (node: Raw) => boolean): Raw | null {
  if (match(node)) return node;
  for (const child of node.children ?? []) {
    const found = find(child, match);
    if (found) return found;
  }
  return null;
}

function decodeExactly(bytes: Buffer): Buffer {
  const width = bytes.readUInt32BE(16);
  const height = bytes.readUInt32BE(20);
  expect([bytes[24], bytes[25], bytes[28]]).toEqual([8, 6, 0]);
  const parts: Buffer[] = [];
  for (let at = 8; at < bytes.length; at += 12 + bytes.readUInt32BE(at)) {
    if (bytes.toString("latin1", at + 4, at + 8) === "IDAT") parts.push(bytes.subarray(at + 8, at + 8 + bytes.readUInt32BE(at)));
  }
  const raw = inflateSync(Buffer.concat(parts));
  const stride = width * 4;
  const out = Buffer.alloc(stride * height);
  for (let y = 0; y < height; y += 1) {
    const filter = raw[y * (stride + 1)];
    for (let x = 0; x < stride; x += 1) {
      const left = x >= 4 ? out[y * stride + x - 4] : 0;
      const up = y ? out[(y - 1) * stride + x] : 0;
      const corner = x >= 4 && y ? out[(y - 1) * stride + x - 4] : 0;
      const guess = left + up - corner;
      const [a, b, c] = [Math.abs(guess - left), Math.abs(guess - up), Math.abs(guess - corner)];
      const paeth = a <= b && a <= c ? left : b <= c ? up : corner;
      out[y * stride + x] = raw[y * (stride + 1) + 1 + x] + [0, left, up, (left + up) >> 1, paeth][filter];
    }
  }
  return out;
}

const byId =(project: string, screen: string, id: string) => find(readScreen(project, screen).root, (node) => node.id === id);

async function open(page: Page, server: RunningServer, screen: string): Promise<void> {
  await page.goto(`${server.url}#/screen/${screen}`);
  await expect(page.getByTestId("canvas-image")).toBeVisible();
  await expect(page.getByTestId("layer-root")).toBeVisible();
}

test.describe("photos", () => {
  let server: RunningServer | null = null;
  let project: string | null = null;

  test.beforeEach(async () => {
    project = copyFixture("photos");
    server = await startServer(project);
  });

  test.afterEach(() => {
    cleanup(server, project);
  });

  test("insert_photo_writes_photo_src", async ({ page }) => {
    await open(page, server!, "m11-photo-feed");
    await page.getByTestId("insert-button").click();
    await page.getByTestId("insert-photo").click();
    await expect(page.getByTestId("photo-picker-search")).toBeFocused();
    await expect(page.locator("[data-photo] img").first()).toHaveJSProperty("complete", true);
    await shot(page, "picker-open");
    const first = await page.locator("[data-photo]").nth(0).boundingBox();
    const below = await page.locator("[data-photo]").nth(4).boundingBox();
    expect(first!.height).toBeGreaterThan(90);
    expect(below!.y).toBeGreaterThanOrEqual(first!.y + first!.height);
    await page.getByTestId("photo-picker-category").selectOption("food");
    await expect(page.getByTestId("photo-picker-status")).toHaveText("12 photos");
    await page.getByTestId("photo-picker-search").fill("ramen");
    await expect(page.locator("[data-photo]").nth(3)).toHaveCount(0);
    await expect(page.locator("[data-photo]")).not.toHaveCount(0);
    const tile = page.locator("[data-photo]").first();
    await tile.hover();
    await expect(page.getByTestId("photo-picker-credit")).not.toHaveText("Point at a photo to see its author");
    await shot(page, "picker-search");
    const id = await tile.getAttribute("data-photo");
    await tile.click();
    await expect(page.getByTestId("photo-picker")).toHaveCount(0);
    await expect.poll(() => find(readScreen(project!, "m11-photo-feed").root, (node) => node.src === `photo:${id}`)).toMatchObject({ type: "image", size: { w: 160, h: 120 }, radius: 12 });
    await expect(page.getByTestId("render-warnings")).toHaveCount(0);
  });

  test("fill_pick_photo_replaces_src", async ({ page }) => {
    const changed = readScreen(project!, "m11-photo-feed");
    const card = find(changed.root, (node) => node.id === "item-ramen")!;
    card.fill ={ type: "image", src: "photo:food/ramen", fit: "cover" };
    writeFileSync(screenFile(project!, "m11-photo-feed"), `${JSON.stringify(changed, null, 2)}\n`);
    await open(page, server!, "m11-photo-feed");
    await page.getByTestId("layer-item-ramen").click();
    await expect(page.getByTestId("source-photo-fill.src")).toContainText("photo:food/ramen \u2192");
    await page.getByTestId("pick-photo-fill.src").scrollIntoViewIfNeeded();
    await shot(page, "photo-properties");
    await page.getByTestId("pick-photo-fill.src").click();
    await expect(page.locator('[data-photo][aria-current="true"]')).toHaveCount(1);
    const tile = page.locator("[data-photo]:not([aria-current])").first();
    const id = await tile.getAttribute("data-photo");
    await tile.click();
    await expect.poll(() => byId(project!, "m11-photo-feed", "item-ramen")?.fill).toEqual({ type: "image", src: `photo:${id}`, fit: "cover" });
    await expect(page.getByTestId("source-photo-fill.src")).toContainText(`photo:${id}`);
  });

  test("shows_the_warning_of_an_unknown_photo", async ({ page }) => {
    const changed = readScreen(project!, "m11-photo-feed");
    find(changed.root, (node) => node.id === "dish-ramen")!.src = "photo:zzz/ramen";
    writeFileSync(screenFile(project!, "m11-photo-feed"), `${JSON.stringify(changed, null, 2)}\n`);
    await open(page, server!, "m11-photo-feed");
    await expect(page.getByTestId("render-warnings")).toContainText('dish-ramen asks for "photo:zzz/ramen", which does not name a bundled photo');
    await page.getByTestId("render-warning-select-dish-ramen").click();
    await expect(page.getByTestId("photo-problem-src")).toContainText("photo:zzz/ramen");
    await page.getByTestId("pick-photo-src").scrollIntoViewIfNeeded();
    await shot(page, "warning");
    await page.getByTestId("pick-photo-src").click();
    await page.locator("[data-photo]").first().click();
    await expect(page.getByTestId("render-warnings")).toHaveCount(0);
    await expect(page.getByTestId("photo-problem-src")).toHaveCount(0);
  });

  test("a_click_on_the_pickers_own_text_keeps_the_keys_in_it", async ({ page }) => {
    const src = () => byId(project!, "m11-photo-feed", "dish-ramen")?.src;
    const inside = () => page.getByTestId("photo-picker").evaluate((dialog) => dialog.contains(document.activeElement));
    await open(page, server!, "m11-photo-feed");
    await page.getByTestId("layer-dish-ramen").click();
    await page.getByTestId("pick-photo-src").click();
    await page.getByTestId("photo-tile-food-04").click();
    await expect.poll(src).toBe("photo:food-04");
    for (const place of [page.getByTestId("photo-picker-status"), page.getByTestId("photo-picker-licence"), page.getByRole("heading", { name: "Choose a photo" })]) {
      await page.getByTestId("pick-photo-src").click();
      await expect(page.getByTestId("photo-picker-status")).toHaveText("54 photos");
      await place.click();
      expect(await inside()).toBe(true);
      await page.keyboard.press("Control+z");
      await page.keyboard.press("Shift+Tab");
      expect(await inside()).toBe(true);
      await place.click();
      await page.keyboard.press("Escape");
      await expect(page.getByTestId("photo-picker")).toHaveCount(0);
      await page.waitForTimeout(300);
      expect(src()).toBe("photo:food-04");
    }
    await page.getByTestId("pick-photo-src").click();
    await page.getByTestId("photo-picker-status").click();
    await page.keyboard.press("Control+z");
    await page.getByTestId("photo-tile-food-05").click();
    await expect.poll(src).toBe("photo:food-05");
  });

  test("closing_what_insert_opened_returns_to_the_insert_button", async ({ page }) => {
    await open(page, server!, "m11-photo-feed");
    const insert = page.getByTestId("insert-button");
    await insert.click();
    await page.getByTestId("insert-photo").click();
    await expect(page.getByTestId("photo-picker-search")).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(insert).toBeFocused();
    await insert.click();
    await page.getByTestId("insert-photo").click();
    await page.getByTestId("photo-tile-food-04").click();
    await expect(page.getByTestId("photo-picker")).toHaveCount(0);
    await page.keyboard.press("Space");
    await expect(insert).toHaveAttribute("aria-expanded", "false");
    await expect(page.getByTestId("insert-menu")).toHaveCount(0);
  });

  test("space_after_the_snippet_form_inserts_does_not_open_the_menu_again", async ({ page }) => {
    await open(page, server!, "m11-photo-feed");
    const insert = page.getByTestId("insert-button");
    await insert.click();
    await page.getByTestId("snippet-options-tab-bar").click();
    await page.getByTestId("snippet-form-insert").click();
    await expect(page.getByTestId("snippet-form")).toHaveCount(0);
    await page.keyboard.press("Space");
    await expect(insert).toHaveAttribute("aria-expanded", "false");
    await expect(page.getByTestId("insert-menu")).toHaveCount(0);
  });

  test("m11_canvas_budget_photo_feed", async ({ page }) => {
    await page.addInitScript(() => {
      (globalThis as { __PROTODACTYL_PERF__?: boolean }).__PROTODACTYL_PERF__ = true;
    });
    await open(page, server!, "m11-photo-feed");
    await page.waitForFunction(() => performance.getEntriesByName("protodactyl:painted").length > 0);
    await page.waitForTimeout(500);
    const samples: number[] = [];
    for (let index = 0; index < 20; index += 1) {
      const before = await page.evaluate(() => performance.getEntriesByName("protodactyl:painted").length);
      const result = runCli(project!, ["node", "set", "m11-photo-feed/name-ramen", `text=Edit ${index}`]);
      expect(result.status, result.stderr).toBe(0);
      await page.waitForFunction((count) => performance.getEntriesByName("protodactyl:painted").length > count, before, { timeout: 10000 });
      await page.waitForTimeout(400);
      const sample = await page.evaluate((count) => {
        const changed = performance.getEntriesByName("protodactyl:changed");
        const painted = performance.getEntriesByName("protodactyl:painted");
        const last = painted[painted.length - 1].startTime;
        const previous = count > 0 ? painted[count - 1].startTime : 0;
        const start = changed.find((entry) => entry.startTime > previous && entry.startTime <= last);
        return start ? last - start.startTime : -1;
      }, before);
      expect(sample).toBeGreaterThanOrEqual(0);
      samples.push(sample);
    }
    const sorted = [...samples].sort((a, b) => a - b);
    const median = (sorted[9] + sorted[10]) / 2;
    console.log(`m11_canvas_budget_photo_feed samples=${samples.map((value) => value.toFixed(1)).join(",")} median=${median.toFixed(1)}ms`);
    expect(median).toBeLessThan(50);
  });
});

test.describe("platforms", () => {
  let server: RunningServer | null = null;
  let project: string | null = null;

  test.beforeEach(async () => {
    project = copyFixture("adaptive");
    server = await startServer(project);
  });

  test.afterEach(() => {
    cleanup(server, project);
  });

  test("snippet_form_offers_platform", async ({ page }) => {
    await open(page, server!, "m11-adaptive");
    await page.getByTestId("insert-button").click();
    await page.getByTestId("snippet-options-tab-bar").click();
    await expect(page.getByTestId("snippet-param-platform")).toHaveValue("adaptive");
    await expect(page.getByTestId("snippet-about-platform")).toContainText("iOS");
    await page.getByTestId("snippet-param-platform").selectOption("android");
    await expect(page.getByTestId("snippet-form-insert")).toBeInViewport({ ratio: 1 });
    expect((await page.getByTestId("snippet-form").boundingBox())!.height).toBeGreaterThan(120);
    await shot(page, "snippet-form");
    const before = readFileSync(screenFile(project!, "m11-adaptive"), "utf8");
    await page.getByTestId("snippet-form-insert").click();
    await expect(page.getByTestId("snippet-form")).toHaveCount(0);
    await expect.poll(() => readFileSync(screenFile(project!, "m11-adaptive"), "utf8")).not.toBe(before);
    const added = readScreen(project!, "m11-adaptive").root.children.filter((node: Raw) => !before.includes(`"id": "${node.id}"`));
    expect(added).toHaveLength(1);
    expect(JSON.stringify(added)).not.toContain('"platform"');
    expect(JSON.stringify(added)).not.toContain("platformSet");
  });

  test("the_snippet_form_keeps_the_keys_and_gives_the_focus_back", async ({ page }) => {
    const text = () => readFileSync(screenFile(project!, "m11-adaptive"), "utf8");
    const before = text();
    await open(page, server!, "m11-adaptive");
    await page.getByTestId("insert-button").click();
    await page.getByTestId("insert-snippet-chip-row").click();
    await expect.poll(text).not.toBe(before);
    const edited = text();
    await page.getByTestId("insert-button").click();
    await page.getByTestId("snippet-options-tab-bar").click();
    await page.getByTestId("snippet-about-platform").click();
    await page.keyboard.press("Control+z");
    await page.waitForTimeout(300);
    expect(text()).toBe(edited);
    await page.getByTestId("snippet-form-back").click();
    await expect(page.getByTestId("snippet-options-tab-bar")).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(page.getByTestId("insert-menu")).toHaveCount(0);
    await page.getByTestId("insert-button").click();
    await page.getByTestId("snippet-options-tab-bar").click();
    await page.getByTestId("snippet-about-platform").click();
    await page.keyboard.press("Escape");
    await expect(page.getByTestId("snippet-form")).toHaveCount(0);
    await expect(page.getByTestId("insert-button")).toBeFocused();
  });

  test("layers_shows_hidden_android_nodes_on_iphone", async ({ page }) => {
    await open(page, server!, "m11-adaptive");
    const before = readFileSync(screenFile(project!, "m11-adaptive"), "utf8");
    await expect(page.getByTestId("platform-ios")).toHaveAttribute("aria-pressed", "true");
    const row = page.getByTestId("layers-platform-hidden");
    await expect(row).toHaveText("12 nodes for Android are hidden on this device");
    await row.click();
    await expect(page.locator("[data-hidden-id]")).toHaveCount(12);
    expect(await page.getByTestId("layers-platform-hidden").evaluate((element) => element.scrollWidth <= element.clientWidth && element.getBoundingClientRect().right <= 240)).toBe(true);
    await shot(page, "platform-ios");
    const entry = page.locator("[data-hidden-id]").first();
    const id = await entry.getAttribute("data-hidden-id");
    await entry.click();
    await expect(page.getByTestId("platform-android")).toHaveAttribute("aria-pressed", "true");
    await expect(page.getByTestId("device-picker")).toHaveValue("pixel-8");
    await expect(page.getByTestId(`layer-platform-${id}`)).toHaveText("Android");
    await expect(row).toHaveText("7 nodes for iOS are hidden on this device");
    await page.getByTestId(`layer-platform-${id}`).scrollIntoViewIfNeeded();
    await expect(page.getByTestId(`layer-platform-${id}`)).toBeInViewport({ ratio: 1 });
    await shot(page, "platform-android");
    await page.getByTestId("platform-ios").click();
    await expect(row).toHaveText("12 nodes for Android are hidden on this device");
    expect(readFileSync(screenFile(project!, "m11-adaptive"), "utf8")).toBe(before);
  });

  test("platform_values_are_edited_added_and_removed", async ({ page }) => {
    const target = find(readScreen(project!, "m11-adaptive").root, (node) => node.platformSet?.android?.["size.h"] === 48 && !node.platform)!;
    const set = () => byId(project!, "m11-adaptive", target.id)?.platformSet;
    await open(page, server!, "m11-adaptive");
    await page.getByTestId(`layer-${target.id}`).click();
    const value = page.getByTestId("input-platformSet.android.size.h");
    await expect(value).toHaveValue("48");
    await value.fill("52");
    await value.press("Enter");
    await expect.poll(() => set()?.android["size.h"]).toBe(52);
    await page.getByTestId("platform-add-form").selectOption("android");
    await page.getByTestId("platform-add-path").fill("opacity");
    await page.getByTestId("platform-add-value").fill("0.5");
    await page.getByTestId("platform-add").click();
    await expect(page.getByTestId("input-platformSet.android.opacity")).toHaveValue("0.5");
    expect(set().android.opacity).toBe(0.5);
    await page.getByTestId("platform-add").scrollIntoViewIfNeeded();
    await shot(page, "platform-properties");
    await page.getByTestId("reset-platformSet.android.opacity").click();
    await expect.poll(() => set()).toEqual({ ...target.platformSet, android: { ...target.platformSet.android, "size.h": 52 } });
    await page.getByTestId("platform-add-path").fill("nonsense");
    await page.getByTestId("platform-add-value").fill("1");
    await page.getByTestId("platform-add").click();
    await expect(page.getByTestId("error-platformSet")).toBeVisible();
    await shot(page, "platform-refused");
  });
});

test("the_last_platform_value_of_a_component_is_removed_like_the_cli_does", async ({ page }) => {
  const project = copyFixture("basic");
  const twin = copyFixture("basic");
  let server: RunningServer | null = null;
  const bytes = (root: string) => readFileSync(path.join(root, "design", "components", "button.json"), "utf8");
  const cli = (value: string) => {
    const result = runCli(twin, ["component", "set", "button", value]);
    expect(result.status, result.stderr).toBe(0);
  };
  try {
    server = await startServer(project);
    await page.goto(`${server.url}#/component/button`);
    await expect(page.getByTestId("component-canvas-image")).toBeVisible();
    await page.getByTestId("platform-add-path").fill("size.h");
    await page.getByTestId("platform-add-value").fill("30");
    await page.getByTestId("platform-add").click();
    const reset = page.getByTestId("reset-platformSet.android.size.h");
    await expect(reset).toBeVisible();
    cli('base.platformSet={"android":{"size.h":30}}');
    await expect.poll(() => bytes(project)).toBe(bytes(twin));
    const added = bytes(project);
    await reset.click();
    await expect(reset).toHaveCount(0);
    cli("base.platformSet={}");
    await expect.poll(() => bytes(project)).toBe(bytes(twin));
    expect(bytes(project)).not.toContain("platformSet");
    await page.keyboard.press("Control+z");
    await expect.poll(() => bytes(project)).toBe(added);
    await expect(reset).toBeVisible();
  } finally {
    cleanup(server, project);
    cleanup(null, twin);
  }
});

for (const entry of [
  { golden: "m11-photos@2x", fixture: "photos", screen: "m11-photos", device: null, scale: 2 },
  { golden: "m11-adaptive-ios@1x", fixture: "adaptive", screen: "m11-adaptive", device: null, scale: 1 },
  { golden: "m11-adaptive-android@1x", fixture: "adaptive", screen: "m11-adaptive", device: "pixel-8", scale: 1 },
]) {
  test(`canvas_matches_cli_render_for_m11_cases ${entry.golden}`, async ({ browser }) => {
    const golden = readFileSync(path.join(repoRoot, "crates", "protodactyl-render", "tests", "golden", `${entry.golden}.png`));
    const project = copyFixture(entry.fixture);
    let server: RunningServer | null = null;
    const context = await browser.newContext({ deviceScaleFactor: entry.scale, viewport: { width: 1440, height: 900 } });
    try {
      server = await startServer(project);
      const page = await context.newPage();
      await page.addInitScript(() => {
        (globalThis as { __PROTODACTYL_TEST__?: boolean }).__PROTODACTYL_TEST__ = true;
      });
      await open(page, server, entry.screen);
      await withoutFrame(page);
      if (entry.device) await page.getByTestId("device-picker").selectOption(entry.device);
      await page.waitForFunction(
        ([width, height]) => {
          const last = (globalThis as { __PROTODACTYL_LAST_RENDER__?: { width: number; height: number } }).__PROTODACTYL_LAST_RENDER__;
          return last?.width === width && last.height === height;
        },
        [golden.readUInt32BE(16), golden.readUInt32BE(20)],
      );
      const differing = await page.evaluate((base64) => {
        const { rgba, width } = (globalThis as unknown as { __PROTODACTYL_LAST_RENDER__: { rgba: Uint8ClampedArray; width: number } }).__PROTODACTYL_LAST_RENDER__;
        const expected = atob(base64);
        if (rgba.length !== expected.length) return [`${rgba.length} bytes, not ${expected.length}`];
        const wrong: string[] = [];
        for (let index = 0; index < expected.length && wrong.length < 20; index += 1) {
          const by = rgba[index] - expected.charCodeAt(index);
          if (by !== 0) wrong.push(`${(index >> 2) % width},${Math.floor((index >> 2) / width)} channel ${index & 3} by ${by}`);
        }
        return wrong;
      }, decodeExactly(golden).toString("base64"));
      expect(differing).toEqual([]);
    } finally {
      await context.close();
      cleanup(server, project);
    }
  });
}
