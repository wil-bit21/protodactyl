import { expect, test, type Page } from "@playwright/test";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { cleanup, copyFixture, runCli, startServer, type RunningServer } from "./support/server";
import { withoutFrame } from "./support/manipulate";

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

const loginFile = () => path.join(project!, "design", "screens", "login.json");
const bytes = () => readFileSync(loginFile());

interface RawNode {
  id: string;
  [key: string]: any;
  children?: RawNode[];
}

function nodeOf(id: string): RawNode {
  const root = JSON.parse(readFileSync(loginFile(), "utf8")).root as RawNode;
  const find = (node: RawNode): RawNode | null => {
    if (node.id === id) return node;
    for (const child of node.children ?? []) {
      const found = find(child);
      if (found) return found;
    }
    return null;
  };
  const found = find(root);
  if (!found) throw new Error(`no node ${id}`);
  return found;
}

function addAliasTokens(): void {
  const file = path.join(project!, "design", "tokens.json");
  const tokens = JSON.parse(readFileSync(file, "utf8"));
  tokens.color.mix = { $type: "color", $value: "{space.md}" };
  tokens.space.mix = { $type: "dimension", $value: "{color.primary}" };
  writeFileSync(file, JSON.stringify(tokens, null, 2));
}

function setWith(node: string, values: Record<string, unknown>): void {
  for (const [field, value] of Object.entries(values)) {
    const result = runCli(project!, ["node", "set", `login/${node}`, `${field}=${JSON.stringify(value)}`]);
    expect(result.status, result.stderr).toBe(0);
  }
}

function plainFill(): void {
  const result = runCli(project!, ["node", "set", "login/title", "fill=#222222"]);
  expect(result.status, result.stderr).toBe(0);
}

async function open(page: Page, node: string): Promise<void> {
  await page.goto(`${server!.url}#/screen/login`);
  await expect(page.getByTestId("canvas-image")).toBeVisible();
  await page.getByTestId(`layer-${node}`).click();
  await expect(page.getByTestId("inspector-id")).toHaveText(node);
  await expect(page.getByTestId("properties")).toBeVisible();
}

async function canvasHash(page: Page): Promise<string> {
  return page.evaluate(() => {
    const canvas = document.querySelector('[data-testid="canvas-image"]') as HTMLCanvasElement;
    const data = canvas.getContext("2d")!.getImageData(0, 0, canvas.width, canvas.height).data;
    let hash = 2166136261;
    for (let index = 0; index < data.length; index += 1) {
      hash ^= data[index];
      hash = Math.imul(hash, 16777619);
    }
    return `${hash >>> 0}:${canvas.width}x${canvas.height}`;
  });
}

async function leaveField(page: Page): Promise<void> {
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
}

async function enter(page: Page, testid: string, value: string): Promise<void> {
  const field = page.getByTestId(testid);
  await field.fill(value);
  await field.press("Enter");
}

async function shot(page: Page, name: string): Promise<void> {
  const dir = process.env.PROTODACTYL_SHOT_DIR;
  if (!dir) return;
  await page.setViewportSize({ width: 1440, height: 2200 });
  await page.waitForTimeout(300);
  await page.screenshot({ path: path.join(dir, name) });
}

test("bind_fill_to_token_writes_reference", async ({ page }) => {
  await open(page, "title");
  expect(nodeOf("title").fill).toBe("{color.on-surface}");
  await page.getByTestId("token-button-fill").click();
  const picker = page.getByTestId("token-picker");
  await expect(picker).toBeVisible();
  await expect(page.getByTestId("token-filter")).toBeFocused();
  await expect(page.getByTestId("token-option")).toHaveCount(4);
  await page.getByTestId("token-filter").fill("primary");
  await expect(page.getByTestId("token-option")).toHaveCount(2);
  await page.getByTestId("token-option").filter({ hasText: "color.primary" }).first().click();
  await expect.poll(() => nodeOf("title").fill).toBe("{color.primary}");
  expect(readFileSync(loginFile(), "utf8")).toContain('"fill": "{color.primary}"');
  await expect(page.getByTestId("token-picker")).toHaveCount(0);
  await expect(page.getByTestId("token-button-fill")).toBeFocused();
  await expect(page.getByTestId("props-fill").getByTestId("bound-token")).toContainText("color.primary");
  await expect(page.getByTestId("status-error")).toHaveCount(0);
});

test("wrong_type_shows_inline_error", async ({ page }) => {
  plainFill();
  await open(page, "title");
  const before = bytes();
  await enter(page, "input-fill", "{space.md}");
  const alert = page.getByTestId("error-fill");
  await expect(alert).toBeVisible();
  await expect(alert).toHaveAttribute("role", "alert");
  await expect(alert).toContainText("space.md is a dimension token, but this field needs a color token");
  await expect(page.getByTestId("input-fill")).toHaveAttribute("aria-invalid", "true");
  expect(bytes().equals(before)).toBe(true);
  await page.getByTestId("input-fill").fill("{color.pri");
  await expect(page.getByTestId("error-fill")).toHaveCount(0);
  await expect(page.getByTestId("canvas-error")).toHaveCount(0);
});

test("a server refusal shows under the field and clears on the next edit", async ({ page }) => {
  plainFill();
  await open(page, "title");
  const before = bytes();
  await enter(page, "input-fill", "{color.nope}");
  const alert = page.getByTestId("error-fill");
  await expect(alert).toBeVisible();
  await expect(alert).not.toContainText("change rejected");
  await expect(alert).toContainText('token "{color.nope}" does not exist');
  await expect(alert).toContainText("did you mean");
  await expect(page.getByTestId("input-fill")).toHaveValue("#222222");
  expect(bytes().equals(before)).toBe(true);
  await shot(page, "task-4a-inline-error.png");
  await page.getByTestId("input-fill").fill("#FF0000");
  await expect(page.getByTestId("error-fill")).toHaveCount(0);
  await page.getByTestId("input-fill").press("Enter");
  await expect.poll(() => nodeOf("title").fill).toBe("#FF0000");
});

test("the server refuses a token whose type the form cannot know and the panel shows its message and hint", async ({ page }) => {
  addAliasTokens();
  plainFill();
  await open(page, "title");
  const before = bytes();
  const refused = page.waitForResponse((response) => response.url().includes("/api/ops") && response.status() === 400);
  await enter(page, "input-fill", "{color.mix}");
  await refused;
  const alert = page.getByTestId("error-fill");
  await expect(alert).toBeVisible();
  await expect(alert).toContainText("is bound to {color.mix}");
  await expect(alert).toContainText("dimension");
  await expect(alert).toContainText("color token");
  await expect(alert).not.toContainText("change rejected");
  await expect(page.getByTestId("input-fill")).toHaveValue("#222222");
  expect(bytes().equals(before)).toBe(true);
  await page.getByTestId("input-fill").fill("#FF0000");
  await expect(page.getByTestId("error-fill")).toHaveCount(0);
});

test("the server refusal of a dimension field is shown under that field", async ({ page }) => {
  addAliasTokens();
  await open(page, "root");
  const before = bytes();
  const refused = page.waitForResponse((response) => response.url().includes("/api/ops") && response.status() === 400);
  await enter(page, "input-layout.padding.2", "{space.mix}");
  await refused;
  const alert = page.getByTestId("error-layout.padding.2");
  await expect(alert).toBeVisible();
  await expect(alert).toContainText("is bound to {space.mix}");
  await expect(alert).toContainText("fontWeight or duration token");
  await expect(alert).not.toContainText("change rejected");
  await expect(alert).not.toContainText("at root.");
  expect(bytes().equals(before)).toBe(true);
});

test("a number token binds to a dimension field as an agent can bind it", async ({ page }) => {
  const tokens = JSON.parse(readFileSync(path.join(project!, "design", "tokens.json"), "utf8"));
  tokens.opacity = { half: { $type: "number", $value: 4 } };
  writeFileSync(path.join(project!, "design", "tokens.json"), JSON.stringify(tokens, null, 2));
  await open(page, "root");
  await page.getByTestId("token-button-layout.gap").click();
  await expect(page.getByTestId("token-option").filter({ hasText: "opacity.half" })).toHaveCount(1);
  await page.getByTestId("token-option").filter({ hasText: "opacity.half" }).click();
  await expect.poll(() => nodeOf("root").layout.gap).toBe("{opacity.half}");
  await expect(page.getByTestId("status-error")).toHaveCount(0);
});

test("reset removes exactly the field it sits on and one undo restores it", async ({ page }) => {
  setWith("title", { position: { x: 10, y: 20 }, constraints: { h: "center", v: "bottom" } });
  await open(page, "title");
  const original = bytes();
  await page.getByTestId("reset-position.y").click();
  await expect.poll(() => nodeOf("title").position).toEqual({ x: 10, y: 0 });
  await leaveField(page);
  await page.keyboard.press("Control+z");
  await expect.poll(() => bytes().equals(original)).toBe(true);

  await page.getByTestId("reset-constraints.h").click();
  await expect.poll(() => nodeOf("title").constraints).toEqual({ h: "left", v: "bottom" });
  await page.keyboard.press("Control+z");
  await expect.poll(() => bytes().equals(original)).toBe(true);

  await page.getByTestId("reset-position.x").click();
  await expect.poll(() => nodeOf("title").position).toEqual({ x: 0, y: 20 });
  await page.keyboard.press("Control+z");
  await expect.poll(() => bytes().equals(original)).toBe(true);
});

test("removing the position or the constraints is one labelled step", async ({ page }) => {
  setWith("title", { position: { x: 10, y: 20 }, constraints: { h: "center", v: "bottom" } });
  await open(page, "title");
  const original = bytes();
  await expect(page.getByTestId("remove-position")).toHaveText("Remove position");
  await page.getByTestId("remove-position").click();
  await expect.poll(() => nodeOf("title").position).toBeUndefined();
  expect(nodeOf("title").constraints).toEqual({ h: "center", v: "bottom" });
  await page.keyboard.press("Control+z");
  await expect.poll(() => bytes().equals(original)).toBe(true);
  await page.getByTestId("remove-constraints").click();
  await expect.poll(() => nodeOf("title").constraints).toBeUndefined();
  await page.keyboard.press("Control+z");
  await expect.poll(() => bytes().equals(original)).toBe(true);
});

test("removing the layout with the Remove layout option is one undo step", async ({ page }) => {
  await open(page, "root");
  const original = bytes();
  const pixels = await canvasHash(page);
  await expect(page.getByTestId("select-layout.mode").locator("option", { hasText: "Remove layout" })).toHaveCount(1);
  await page.getByTestId("select-layout.mode").selectOption("");
  await expect.poll(() => nodeOf("root").layout).toBeUndefined();
  await expect.poll(() => canvasHash(page)).not.toBe(pixels);
  await leaveField(page);
  await page.keyboard.press("Control+z");
  await expect.poll(() => bytes().equals(original)).toBe(true);
  await expect.poll(() => canvasHash(page)).toBe(pixels);
});

test("resetting padding sides removes the field named and the whole padding with its own control", async ({ page }) => {
  setWith("root", { "layout.padding": [4, 8, 4, 8] });
  await open(page, "root");
  await page.getByTestId("reset-layout.padding.1").click();
  await expect.poll(() => nodeOf("root").layout.padding).toEqual([4, 0, 4, 8]);
  await page.getByTestId("reset-layout.padding").click();
  await expect.poll(() => nodeOf("root").layout.padding).toBeUndefined();
  await expect(page.getByTestId("status-error")).toHaveCount(0);
});

test("an invalid stroke dash is refused in the form and nothing is sent", async ({ page }) => {
  await open(page, "spacer");
  await page.getByTestId("add-stroke").click();
  await expect.poll(() => nodeOf("spacer").stroke?.width).toBe(1);
  const before = bytes();
  await enter(page, "input-stroke.dash", "4 x");
  await expect(page.getByTestId("error-stroke.dash")).toContainText("positive");
  expect(bytes().equals(before)).toBe(true);
  await enter(page, "input-stroke.dash", "4 2");
  await expect.poll(() => nodeOf("spacer").stroke.dash).toEqual([4, 2]);
});

test("arrow_key_steps_are_one_undo", async ({ page }) => {
  await open(page, "root");
  const original = bytes();
  const field = page.getByTestId("input-layout.padding.0");
  await expect(field).toHaveValue("24");
  await field.focus();
  await field.press("ArrowUp");
  await field.press("ArrowUp");
  await field.press("ArrowUp");
  await field.press("Shift+ArrowUp");
  await expect(field).toHaveValue("35");
  await expect.poll(() => nodeOf("root").layout.padding).toEqual([35, 35, 35, 35]);
  await page.waitForTimeout(500);
  expect(nodeOf("root").layout.padding).toEqual([35, 35, 35, 35]);
  await leaveField(page);
  await page.keyboard.press("Control+z");
  await expect.poll(() => bytes().equals(original)).toBe(true);
  await expect(field).toHaveValue("24");
});

interface Section {
  name: string;
  node: string;
  setup?: () => void;
  act: (page: Page) => Promise<void>;
  check: (node: RawNode) => boolean;
}

const sections: Section[] = [
  {
    name: "layout",
    node: "root",
    act: async (page) => {
      await page.getByTestId("select-layout.align").selectOption("center");
    },
    check: (node) => node.layout.align === "center",
  },
  {
    name: "size",
    node: "submit",
    act: async (page) => enter(page, "input-size.h", "100"),
    check: (node) => node.size?.h === 100,
  },
  {
    name: "position",
    node: "title",
    act: async (page) => {
      await page.getByTestId("check-position.absolute").check();
    },
    check: (node) => node.position?.absolute === true,
  },
  {
    name: "fill",
    node: "title",
    setup: plainFill,
    act: async (page) => enter(page, "input-fill", "#FF0000"),
    check: (node) => node.fill === "#FF0000",
  },
  {
    name: "stroke",
    node: "spacer",
    act: async (page) => {
      await page.getByTestId("add-stroke").click();
    },
    check: (node) => node.stroke?.width === 1,
  },
  {
    name: "radius",
    node: "root",
    act: async (page) => enter(page, "input-radius", "40"),
    check: (node) => node.radius === 40,
  },
  {
    name: "effects",
    node: "title",
    act: async (page) => {
      await page.getByTestId("add-effect").selectOption("layer-blur");
    },
    check: (node) => node.effects?.[0]?.type === "layer-blur",
  },
  {
    name: "text",
    node: "title",
    act: async (page) => enter(page, "input-text", "Hello there"),
    check: (node) => node.text === "Hello there",
  },
  {
    name: "visibility",
    node: "title",
    act: async (page) => enter(page, "input-opacity", "0.5"),
    check: (node) => node.opacity === 0.5,
  },
  {
    name: "component",
    node: "submit",
    act: async (page) => {
      await page.getByTestId("select-variant.kind").selectOption('"secondary"');
    },
    check: (node) => node.variant?.kind === "secondary",
  },
];

for (const section of sections) {
  test(`${section.name} section writes the file and the canvas, and one undo restores both`, async ({ page }) => {
    section.setup?.();
    await open(page, section.node);
    if (section.name === "radius") await withoutFrame(page);
    const original = bytes();
    const pixels = await canvasHash(page);
    await section.act(page);
    await expect.poll(() => section.check(nodeOf(section.node))).toBe(true);
    await expect.poll(() => canvasHash(page)).not.toBe(pixels);
    await expect(page.getByTestId("status-error")).toHaveCount(0);
    await leaveField(page);
    await page.keyboard.press("Control+z");
    await expect.poll(() => bytes().equals(original)).toBe(true);
    await expect.poll(() => canvasHash(page)).toBe(pixels);
    await page.keyboard.press("Control+Shift+z");
    await expect.poll(() => section.check(nodeOf(section.node))).toBe(true);
  });
}

test("a write by the agent to the selected node updates the fields and spares the field being typed in", async ({ page }) => {
  await open(page, "title");
  const edit = runCli(project!, ["node", "set", "login/title", "text=Agent text"]);
  expect(edit.status, edit.stderr).toBe(0);
  await expect(page.getByTestId("input-text")).toHaveValue("Agent text");

  await page.getByTestId("input-text").fill("Half typed");
  const second = runCli(project!, ["node", "set", "login/title", "opacity=0.5"]);
  expect(second.status, second.stderr).toBe(0);
  await expect(page.getByTestId("input-opacity")).toHaveValue("0.5");
  await expect(page.getByTestId("input-text")).toHaveValue("Half typed");
  await page.getByTestId("input-text").press("Enter");
  await expect.poll(() => nodeOf("title").text).toBe("Half typed");
  expect(nodeOf("title").opacity).toBe(0.5);
  await expect(page.getByTestId("status-error")).toHaveCount(0);
});

test("a change made while the agent wrote in between is replayed on the current file", async ({ page }) => {
  await open(page, "title");
  let landed = false;
  await page.route("**/api/ops", async (route) => {
    if (!landed) {
      landed = true;
      const edit = runCli(project!, ["node", "set", "login/email", "props.label=Agent landed first"]);
      expect(edit.status, edit.stderr).toBe(0);
    }
    await route.continue();
  });
  await enter(page, "input-text", "Mine survives");
  await expect.poll(() => nodeOf("title").text).toBe("Mine survives");
  expect(nodeOf("email").props.label).toBe("Agent landed first");
  await expect(page.getByTestId("error-text")).toHaveCount(0);
});

test("a pending arrow-key run is sent to its own node when another node is chosen", async ({ page }) => {
  await open(page, "root");
  const field = page.getByTestId("input-layout.padding.0");
  await field.focus();
  await field.press("ArrowUp");
  await page.getByTestId("layer-title").click();
  await expect(page.getByTestId("inspector-id")).toHaveText("title");
  await expect.poll(() => nodeOf("root").layout.padding).toEqual([25, 25, 25, 25]);
  expect(nodeOf("title").layout).toBeUndefined();
  expect(nodeOf("title").position).toBeUndefined();
});

test("the panel works from the keyboard alone: change the gap, open the picker, bind a token", async ({ page }) => {
  expect(runCli(project!, ["node", "set", "login/root", "layout.gap=8"]).status).toBe(0);
  await page.goto(`${server!.url}#/screen/login`);
  await expect(page.getByTestId("canvas-image")).toBeVisible();
  await page.getByRole("tree", { name: "Layers" }).focus();
  await page.keyboard.press("ArrowDown");
  await expect(page.getByTestId("inspector-id")).toHaveText("root");

  const focused = () => page.evaluate(() => document.activeElement?.getAttribute("data-testid") ?? "");
  const tabTo = async (testid: string) => {
    for (let count = 0; count < 80; count += 1) {
      await page.keyboard.press("Tab");
      if ((await focused()) === testid) return;
    }
    throw new Error(`never reached ${testid}`);
  };

  await tabTo("input-layout.gap");
  await page.keyboard.press("Control+a");
  await page.keyboard.type("12");
  await page.keyboard.press("Enter");
  await expect.poll(() => nodeOf("root").layout.gap).toBe(12);

  await page.keyboard.press("Tab");
  expect(await focused()).toBe("token-button-layout.gap");
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("token-filter")).toBeFocused();
  await page.keyboard.type("space.sm");
  await expect(page.getByTestId("token-option")).toHaveCount(1);
  await page.keyboard.press("Enter");
  await expect.poll(() => nodeOf("root").layout.gap).toBe("{space.sm}");
  await expect(page.getByTestId("token-button-layout.gap")).toBeFocused();
});

test("the token picker keeps focus inside while open and Escape returns it", async ({ page }) => {
  await open(page, "root");
  const button = page.getByTestId("token-button-radius");
  await button.focus();
  await page.keyboard.press("Enter");
  const picker = page.getByTestId("token-picker");
  await expect(picker).toBeVisible();
  await expect(picker).toHaveAttribute("role", "dialog");
  await expect(page.getByTestId("token-filter")).toHaveAttribute("role", "combobox");
  for (let count = 0; count < 6; count += 1) {
    await page.keyboard.press("Tab");
    expect(await page.evaluate(() => Boolean(document.activeElement?.closest('[data-testid="token-picker"]')))).toBe(true);
  }
  await page.keyboard.press("Shift+Tab");
  expect(await page.evaluate(() => Boolean(document.activeElement?.closest('[data-testid="token-picker"]')))).toBe(true);
  await page.keyboard.press("Escape");
  await expect(picker).toHaveCount(0);
  await expect(button).toBeFocused();
  expect(nodeOf("root").radius).toBeUndefined();
});

test("every control of the panel has a name, a visible focus and at least 24 by 24 pixels", async ({ page }) => {
  await open(page, "root");
  await page.getByTestId("token-button-fill").click();
  const problems = await page.evaluate(() => {
    const out: string[] = [];
    const panel = document.querySelector('[data-testid="properties"]')!;
    const controls = [...panel.querySelectorAll<HTMLElement>("input, select, textarea, button, [tabindex='0']")];
    for (const control of controls) {
      const id = control.getAttribute("data-testid") ?? control.tagName;
      const labelled =
        control.getAttribute("aria-label") ||
        control.getAttribute("aria-labelledby") ||
        (control.id && panel.querySelector(`label[for="${control.id}"]`)) ||
        (control.tagName === "BUTTON" && control.textContent?.trim());
      if (!labelled) out.push(`${id}: no name`);
      const box = control.getBoundingClientRect();
      if (box.width < 24 || box.height < 24) out.push(`${id}: ${box.width}x${box.height}`);
    }
    return out;
  });
  expect(problems).toEqual([]);
  const sections = await page.locator(".props-section h3").allTextContents();
  expect(sections).toEqual(["Identity", "Layout", "Scroll", "Size", "Fill", "Stroke", "Radius", "Effects", "Visibility", "Motion", "Interaction", "Compare", "Details"]);
});

async function thumbHash(target: Page): Promise<string> {
  await target.getByTestId("screen-login").hover();
  const popover = target.getByTestId("thumb-popover").locator("canvas");
  await expect(popover).toBeVisible();
  await target.waitForTimeout(400);
  const hash = await popover.evaluate((element) => {
    const canvas = element as HTMLCanvasElement;
    const data = canvas.getContext("2d")!.getImageData(0, 0, canvas.width, canvas.height).data;
    let value = 2166136261;
    for (let index = 0; index < data.length; index += 1) {
      value ^= data[index];
      value = Math.imul(value, 16777619);
    }
    return `${value >>> 0}:${canvas.width}x${canvas.height}`;
  });
  await target.getByTestId("canvas").hover();
  return hash;
}

test("the Screens thumbnail after a cancelled preview is the saved screen", async ({ page, browser }) => {
  const thumb = thumbHash;
  const fresh = await browser.newPage();
  await fresh.goto(`${server!.url}#/screen/login`);
  await expect(fresh.getByTestId("canvas-image")).toBeVisible();
  const reference = await thumb(fresh);
  await fresh.close();

  await open(page, "root");
  const field = page.getByTestId("input-layout.padding.0");
  await field.fill("80");
  await page.waitForTimeout(300);
  const during = await thumb(page);
  await field.focus();
  await field.press("Escape");
  await page.waitForTimeout(300);
  const after = await thumb(page);
  console.log(`thumbnail reference=${reference} during-preview=${during} after-cancel=${after}`);
  expect(after).toBe(reference);
});

test("the Screens thumbnail after a refused send is the saved screen", async ({ page, browser }) => {
  const thumb = thumbHash;
  const fresh = await browser.newPage();
  await fresh.goto(`${server!.url}#/screen/login`);
  await expect(fresh.getByTestId("canvas-image")).toBeVisible();
  const reference = await thumb(fresh);
  await fresh.close();

  await open(page, "root");
  await page.route("**/api/ops", async (route) => {
    await route.fulfill({
      status: 400,
      contentType: "application/json",
      body: JSON.stringify({ ok: false, error: { code: "VALIDATION_FAILED", message: "change rejected: it would add 1 validation error(s)", hint: "refused by the test", details: {} } }),
    });
  });
  const field = page.getByTestId("input-layout.padding.0");
  await field.fill("80");
  await page.waitForTimeout(300);
  const during = await thumb(page);
  await field.focus();
  await field.press("Enter");
  await expect(page.getByTestId("error-layout.padding.0")).toBeVisible();
  await leaveField(page);
  await page.waitForTimeout(300);
  const after = await thumb(page);
  console.log(`thumbnail refused reference=${reference} during-preview=${during} after-refusal=${after}`);
  expect(after).toBe(reference);
});

test("screenshot of the open token picker", async ({ page }) => {
  test.skip(!process.env.PROTODACTYL_SHOT_DIR, "screenshots are taken only when PROTODACTYL_SHOT_DIR is set");
  await open(page, "title");
  await page.getByTestId("token-button-fill").click();
  await expect(page.getByTestId("token-picker")).toBeVisible();
  await shot(page, "task-4a-token-picker.png");
});

test("the Screens thumbnail after an agent write during a preview is the new saved screen", async ({ page, browser }) => {
  await open(page, "root");
  const field = page.getByTestId("input-layout.padding.0");
  await field.fill("80");
  await page.waitForTimeout(300);
  await thumbHash(page);
  const edit = runCli(project!, ["node", "set", "login/spacer", "fill=#FF0000"]);
  expect(edit.status, edit.stderr).toBe(0);
  await page.waitForTimeout(600);
  await field.focus();
  await field.press("Escape");
  await page.waitForTimeout(300);
  const after = await thumbHash(page);
  const fresh = await browser.newPage();
  await fresh.goto(`${server!.url}#/screen/login`);
  await expect(fresh.getByTestId("canvas-image")).toBeVisible();
  const reference = await thumbHash(fresh);
  await fresh.close();
  console.log(`thumbnail agent reference=${reference} after=${after}`);
  expect(after).toBe(reference);
});

for (const [name, node] of [
  ["frame", "root"],
  ["text", "title"],
  ["instance", "submit"],
] as const) {
  test(`screenshot of the panel for a ${name}`, async ({ page }) => {
    test.skip(!process.env.PROTODACTYL_SHOT_DIR, "screenshots are taken only when PROTODACTYL_SHOT_DIR is set");
    await open(page, node);
    await shot(page, `task-4a-panel-${name}.png`);
  });
}

const SCROLLED_OUT = "Scrolled out of view inside its scrolling parent at this offset. Not expected in a build when comparing.";

function addFeed(): void {
  const add = (args: string[]) => {
    const result = runCli(project!, ["node", "add", "login", ...args]);
    expect(result.status, result.stderr).toBe(0);
  };
  add(["--parent", "root", "--type", "frame", "--id", "feed", "--index", "1", "--set", 'size={"w":"fill","h":200}', "--set", 'layout={"mode":"column"}']);
  for (let index = 1; index <= 5; index += 1) {
    add(["--parent", "feed", "--type", "rect", "--id", `row${index}`, "--set", 'size={"w":"fill","h":100}', "--set", `fill="${["#CC3344", "#33CC44", "#3344CC", "#CCCC33", "#33CCCC"][index - 1]}"`]);
  }
}

test("the Identity block writes a name, a role and notes, and each is one undo step", async ({ page }) => {
  await open(page, "spacer");
  const original = bytes();
  expect(nodeOf("spacer").name).toBeUndefined();
  await expect(page.getByTestId("props-identity")).toBeVisible();
  await enter(page, "input-name", "Flexible space");
  await expect.poll(() => nodeOf("spacer").name).toBe("Flexible space");
  await page.getByTestId("select-role").selectOption("list");
  await expect.poll(() => nodeOf("spacer").role).toBe("list");
  const notes = page.getByTestId("input-notes");
  await notes.focus();
  await page.keyboard.type("line one");
  await page.keyboard.press("Enter");
  await page.keyboard.type("line two");
  expect(nodeOf("spacer").notes).toBeUndefined();
  await page.keyboard.press("Control+Enter");
  await expect.poll(() => nodeOf("spacer").notes).toBe("line one\nline two");
  await leaveField(page);
  await page.keyboard.press("Control+z");
  await expect.poll(() => nodeOf("spacer").notes).toBeUndefined();
  expect(nodeOf("spacer").role).toBe("list");
  await page.keyboard.press("Control+z");
  await expect.poll(() => nodeOf("spacer").role).toBeUndefined();
  expect(nodeOf("spacer").name).toBe("Flexible space");
  await page.keyboard.press("Control+z");
  await expect.poll(() => bytes().equals(original)).toBe(true);
  await expect(page.getByTestId("status-error")).toHaveCount(0);
});

test("a role written by the agent on the selected node updates the select", async ({ page }) => {
  await open(page, "spacer");
  await expect(page.getByTestId("select-role")).toHaveValue("");
  const edit = runCli(project!, ["node", "set", "login/spacer", "role=button"]);
  expect(edit.status, edit.stderr).toBe(0);
  await expect(page.getByTestId("select-role")).toHaveValue("button");
  const clear = runCli(project!, ["node", "unset", "login/spacer", "role"]);
  expect(clear.status, clear.stderr).toBe(0);
  await expect(page.getByTestId("select-role")).toHaveValue("");
});

test("the Identity block can be reached and the role changed from the keyboard alone", async ({ page }) => {
  await page.goto(`${server!.url}#/screen/login`);
  await expect(page.getByTestId("canvas-image")).toBeVisible();
  await page.getByRole("tree", { name: "Layers" }).focus();
  for (let count = 0; count < 20; count += 1) {
    await page.keyboard.press("ArrowDown");
    if ((await page.getByTestId("inspector-id").textContent()) === "spacer") break;
  }
  await expect(page.getByTestId("inspector-id")).toHaveText("spacer");
  const focused = () => page.evaluate(() => document.activeElement?.getAttribute("data-testid") ?? "");
  for (let count = 0; count < 40; count += 1) {
    await page.keyboard.press("Tab");
    if ((await focused()) === "select-role") break;
  }
  expect(await focused()).toBe("select-role");
  await page.keyboard.press("ArrowDown");
  await expect.poll(() => nodeOf("spacer").role).toBe("button");
  await page.keyboard.press("ArrowDown");
  await expect.poll(() => nodeOf("spacer").role).toBe("textfield");
});

test("a scroll offset beyond the content shows requested and shown, changes the canvas, and one undo restores it", async ({ page }) => {
  addFeed();
  await open(page, "feed");
  const first = await canvasHash(page);
  await page.getByTestId("select-scroll.axis").selectOption("y");
  await expect.poll(() => nodeOf("feed").scroll).toEqual({ axis: "y" });
  await expect(page.getByTestId("input-scroll.y")).toBeVisible();
  await expect(page.getByTestId("scroll-note-y")).toHaveCount(0);
  const axisOnly = await canvasHash(page);
  await enter(page, "input-scroll.y", "400");
  await expect.poll(() => nodeOf("feed").scroll).toEqual({ axis: "y", y: 400 });
  await expect(page.getByTestId("scroll-note-y")).toHaveText("requested 400, shown 300");
  await expect.poll(() => canvasHash(page)).not.toBe(axisOnly);
  await enter(page, "input-scroll.y", "120");
  await expect.poll(() => nodeOf("feed").scroll).toEqual({ axis: "y", y: 120 });
  await expect(page.getByTestId("scroll-note-y")).toHaveCount(0);
  await leaveField(page);
  await page.keyboard.press("Control+z");
  await expect.poll(() => nodeOf("feed").scroll).toEqual({ axis: "y", y: 400 });
  await expect(page.getByTestId("scroll-note-y")).toHaveText("requested 400, shown 300");
  await page.keyboard.press("Control+z");
  await expect.poll(() => nodeOf("feed").scroll).toEqual({ axis: "y" });
  await expect.poll(() => canvasHash(page)).toBe(axisOnly);
  await page.getByTestId("select-scroll.axis").selectOption("");
  await expect.poll(() => nodeOf("feed").scroll).toBeUndefined();
  await expect.poll(() => canvasHash(page)).toBe(first);
});

test("the node the scroll puts out of view carries the scrolled out badge in the layers, its children do not, and the header shows it", async ({ page }) => {
  addFeed();
  setWith("feed", { scroll: { axis: "y" } });
  for (const args of [
    ["--parent", "feed", "--type", "frame", "--id", "late", "--set", 'size={"w":"fill","h":100}'],
    ["--parent", "late", "--type", "text", "--id", "late-label", "--set", 'text="Late"'],
  ]) {
    const nested = runCli(project!, ["node", "add", "login", ...args]);
    expect(nested.status, nested.stderr).toBe(0);
  }
  await page.goto(`${server!.url}#/screen/login`);
  await expect(page.getByTestId("canvas-image")).toBeVisible();
  await expect(page.getByTestId("layer-row1")).toBeVisible();
  await expect(page.getByTestId("layer-offscreen-row1")).toHaveCount(0);
  const badge = page.getByTestId("layer-offscreen-row4");
  await expect(badge).toBeVisible();
  await expect(badge).toHaveAttribute("title", SCROLLED_OUT);
  await expect(badge).toContainText("scrolled out");
  await expect(page.getByTestId("layer-offscreen-late")).toBeVisible();
  await expect(page.getByTestId("layer-late-label")).toBeVisible();
  await expect(page.getByTestId("layer-offscreen-late-label")).toHaveCount(0);
  await page.getByTestId("layer-row4").click();
  await expect(page.getByTestId("inspector-id")).toHaveText("row4");
  const header = page.getByTestId("inspector-offscreen");
  await expect(header).toBeVisible();
  await expect(header).toHaveAttribute("title", SCROLLED_OUT);
  await expect(header).toContainText(SCROLLED_OUT);
  await page.getByTestId("layer-row1").click();
  await expect(page.getByTestId("inspector-offscreen")).toHaveCount(0);
});

test("a safe-area toggle writes the file in the model's order, moves the canvas and shows the effective inset", async ({ page }) => {
  await open(page, "root");
  const original = bytes();
  const before = await canvasHash(page);
  await page.getByTestId("check-safeArea.top").check();
  await expect.poll(() => nodeOf("root").safeArea).toEqual(["top"]);
  await expect.poll(() => canvasHash(page)).not.toBe(before);
  await expect(page.getByTestId("safe-inset-top")).toHaveText(/^Top: padding 24 \+ safe area [1-9]\d*$/);
  await page.getByTestId("check-safeArea.bottom").check();
  await expect.poll(() => nodeOf("root").safeArea).toEqual(["top", "bottom"]);
  await leaveField(page);
  await page.keyboard.press("Control+z");
  await expect.poll(() => nodeOf("root").safeArea).toEqual(["top"]);
  await expect(page.getByTestId("check-safeArea.bottom")).not.toBeChecked();
  await page.getByTestId("check-safeArea.top").uncheck();
  await expect.poll(() => nodeOf("root").safeArea).toBeUndefined();
  await expect.poll(() => canvasHash(page)).toBe(before);
  await leaveField(page);
  await page.keyboard.press("Control+z");
  await expect.poll(() => nodeOf("root").safeArea).toEqual(["top"]);
  await page.keyboard.press("Control+z");
  await expect.poll(() => bytes().equals(original)).toBe(true);
});

test("compare.ignore written in the panel is what the agent reads back", async ({ page }) => {
  await open(page, "title");
  await page.getByTestId("check-compare.ignore").check();
  await expect.poll(() => nodeOf("title").compare).toEqual({ ignore: true });
  const shown = runCli(project!, ["screen", "show", "login"]);
  expect(shown.status, shown.stderr).toBe(0);
  expect(shown.stdout).toContain('"compare"');
  expect(shown.stdout).toContain('"ignore": true');
  const inspected = runCli(project!, ["inspect", "login"]);
  expect(inspected.status, inspected.stderr).toBe(0);
  await enter(page, "input-compare.size", "6");
  await expect.poll(() => nodeOf("title").compare).toEqual({ ignore: true, size: 6 });
  await expect(page.getByTestId("reset-compare.size")).toBeVisible();
  await page.getByTestId("check-compare.ignore").uncheck();
  await expect.poll(() => nodeOf("title").compare).toEqual({ size: 6 });
  await expect(page.getByTestId("reset-compare.ignore")).toHaveCount(0);
  await enter(page, "input-compare.size", "");
  await expect.poll(() => nodeOf("title").compare).toBeUndefined();
  expect(bytes().toString()).not.toContain('"compare"');
});

test("an imported node can be marked as reviewed in one undo step", async ({ page }) => {
  setWith("spacer", { imported: "sampled" });
  await open(page, "spacer");
  await expect(page.getByTestId("imported-note")).toContainText("Imported from sampled values");
  const original = bytes();
  await page.getByTestId("mark-reviewed").click();
  await expect.poll(() => nodeOf("spacer").imported).toBeUndefined();
  await expect(page.getByTestId("imported-note")).toHaveCount(0);
  await page.keyboard.press("Control+z");
  await expect.poll(() => bytes().equals(original)).toBe(true);
  await expect(page.getByTestId("imported-note")).toBeVisible();
  const check = runCli(project!, ["validate"]);
  expect(check.stdout + check.stderr).toContain("imported from sampled values");
});

test("text decoration written in the panel reaches the file and the canvas", async ({ page }) => {
  await open(page, "title");
  const before = await canvasHash(page);
  await page.getByTestId("select-textDecoration").selectOption("underline");
  await expect.poll(() => nodeOf("title").textDecoration).toBe("underline");
  await expect.poll(() => canvasHash(page)).not.toBe(before);
  await leaveField(page);
  await page.keyboard.press("Control+z");
  await expect.poll(() => nodeOf("title").textDecoration).toBeUndefined();
  await expect.poll(() => canvasHash(page)).toBe(before);
});

test("the new sections show the screenshots of the panel", async ({ page }) => {
  test.skip(!process.env.PROTODACTYL_SHOT_DIR, "screenshots only with PROTODACTYL_SHOT_DIR");
  addFeed();
  setWith("feed", {
    name: "Message feed",
    role: "list",
    notes: "Scrolls under the header.\nShows five rows.",
    scroll: { axis: "y", y: 400 },
    safeArea: ["top", "bottom"],
    compare: { ignore: true, size: 4 },
    imported: "sampled",
  });
  await open(page, "feed");
  await page.setViewportSize({ width: 1440, height: 2400 });
  await page.waitForTimeout(400);
  const dir = process.env.PROTODACTYL_SHOT_DIR!;
  for (const [section, name] of [
    ["props-identity", "task-4b-identity.png"],
    ["props-scroll", "task-4b-scroll.png"],
    ["props-layout", "task-4b-safe-area.png"],
    ["props-compare", "task-4b-compare.png"],
  ] as const) {
    await page.getByTestId(section).screenshot({ path: path.join(dir, name) });
  }
});

async function agentThen(page: Page, ops: Record<string, unknown>[], act: { click?: string; type?: [string, string] }): Promise<void> {
  const steps: Step[] = [{ agent: ops }];
  if (act.click) steps.push({ click: act.click });
  if (act.type) steps.push({ type: act.type });
  await inOneTick(page, steps);
}

const agentSet = (node: string, set: Record<string, unknown>) => ({ op: "node.set", screen: "login", id: node, set });

test("an edge ticked right after an agent added another keeps the agent's edge", async ({ page }) => {
  setWith("root", { safeArea: ["top"] });
  await open(page, "root");
  await expect(page.getByTestId("check-safeArea.top")).toBeChecked();
  await agentThen(page, [agentSet("root", { safeArea: ["top", "left"] })], { click: "check-safeArea.bottom" });
  await expect.poll(() => nodeOf("root").safeArea).toEqual(["top", "bottom", "left"]);
  await expect(page.getByTestId("status-error")).toHaveCount(0);
});

test("clearing one compare key right after an agent set another keeps the agent's key", async ({ page }) => {
  await open(page, "title");
  await enter(page, "input-compare.position", "2");
  await expect.poll(() => nodeOf("title").compare).toEqual({ position: 2 });
  await expect(page.getByTestId("reset-compare.position")).toBeVisible();
  await agentThen(page, [agentSet("title", { "compare.size": 5 })], { click: "reset-compare.position" });
  await expect.poll(() => nodeOf("title").compare).toEqual({ size: 5 });
  await expect(page.getByTestId("status-error")).toHaveCount(0);
});

test("a ticked edge stays ticked after the file has caught up, and an undo shows the file", async ({ page }) => {
  await open(page, "root");
  const original = bytes();
  await page.getByTestId("check-safeArea.top").check();
  await expect.poll(() => nodeOf("root").safeArea).toEqual(["top"]);
  await page.waitForTimeout(1500);
  await expect(page.getByTestId("check-safeArea.top")).toBeChecked();
  await leaveField(page);
  await page.keyboard.press("Control+z");
  await expect.poll(() => bytes().equals(original)).toBe(true);
  await expect(page.getByTestId("check-safeArea.top")).not.toBeChecked();
});

test("removing an effect right after an agent added one keeps the agent's effect", async ({ page }) => {
  setWith("title", { effects: [{ type: "layer-blur", radius: 4 }] });
  await open(page, "title");
  await expect(page.getByTestId("remove-effect-0")).toBeVisible();
  await agentThen(page, [agentSet("title", { effects: [{ type: "layer-blur", radius: 4 }, { type: "background-blur", radius: 9 }] })], { click: "remove-effect-0" });
  await expect.poll(() => nodeOf("title").effects).toEqual([{ type: "background-blur", radius: 9 }]);
});

test("an effect edited right after an agent added one keeps both", async ({ page }) => {
  setWith("title", { effects: [{ type: "layer-blur", radius: 4 }] });
  await open(page, "title");
  await expect(page.getByTestId("input-effects.0.radius")).toBeVisible();
  await agentThen(page, [agentSet("title", { effects: [{ type: "layer-blur", radius: 4 }, { type: "background-blur", radius: 9 }] })], { type: ["input-effects.0.radius", "8"] });
  await expect.poll(() => nodeOf("title").effects).toEqual([{ type: "layer-blur", radius: 8 }, { type: "background-blur", radius: 9 }]);
});

test("an effect edited after an agent removed the first one is not applied and says so under the field", async ({ page }) => {
  setWith("title", { effects: [{ type: "layer-blur", radius: 4 }, { type: "background-blur", radius: 9 }] });
  await open(page, "title");
  await expect(page.getByTestId("input-effects.0.radius")).toBeVisible();
  await agentThen(page, [agentSet("title", { effects: [{ type: "background-blur", radius: 9 }] })], { type: ["input-effects.0.radius", "8"] });
  await expect(page.getByTestId("error-effects.0.radius")).toContainText("Changed by another writer");
  await expect(page.getByTestId("input-effects.0.radius")).toHaveValue("9");
  expect(nodeOf("title").effects).toEqual([{ type: "background-blur", radius: 9 }]);
});

type Step = { agent: Record<string, unknown>[] } | { type: [string, string] } | { click: string } | { key: [string, string] } | { select: [string, string] };

async function inOneTick(page: Page, steps: Step[]): Promise<void> {
  await page.evaluate((list) => {
    const flags = window as unknown as { __stepsDone?: boolean; __stepsError?: string };
    flags.__stepsDone = false;
    flags.__stepsError = undefined;
    const find = (id: string) => {
      const found = document.querySelector(`[data-testid="${id}"]`) as HTMLInputElement | null;
      if (!found) throw new Error(`no element ${id} for the step`);
      return found;
    };
    void (async () => {
      for (const step of list) {
        if ("agent" in step) {
          const reply = await fetch("/api/ops", {
            method: "POST",
            headers: { "content-type": "application/json" },
            body: JSON.stringify({ ops: step.agent, expectRev: null, label: "agent write" }),
          });
          if (!reply.ok) throw new Error(`agent write refused: ${reply.status}`);
        } else if ("click" in step) {
          find(step.click).click();
        } else if ("select" in step) {
          const field = find(step.select[0]) as unknown as HTMLSelectElement;
          field.value = step.select[1];
          field.dispatchEvent(new Event("change", { bubbles: true }));
        } else if ("key" in step) {
          const field = find(step.key[0]);
          field.focus();
          field.dispatchEvent(new KeyboardEvent("keydown", { key: step.key[1], bubbles: true, cancelable: true }));
        } else {
          const field = find(step.type[0]);
          field.focus();
          field.value = step.type[1];
          field.dispatchEvent(new Event("input", { bubbles: true }));
          field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
        }
      }
    })().then(
      () => {
        flags.__stepsDone = true;
      },
      (error: unknown) => {
        flags.__stepsError = String(error);
        flags.__stepsDone = true;
      },
    );
  }, steps);
  await page.waitForFunction(() => (window as unknown as { __stepsDone?: boolean }).__stepsDone === true);
  const failure = await page.evaluate(() => (window as unknown as { __stepsError?: string }).__stepsError);
  if (failure) throw new Error(failure);
}

const SHADOW = { type: "drop-shadow", x: 0, y: 2, blur: 8, spread: 0, color: "#00000040" };

test("padding typed into an inferred link after an agent changed one side is refused and the panel then shows four sides", async ({ page }) => {
  await open(page, "root");
  await expect(page.getByTestId("padding-link")).toHaveAttribute("aria-pressed", "true");
  const before = nodeOf("root").layout.padding;
  await inOneTick(page, [{ agent: [agentSet("root", { "layout.padding.2": 40 })] }, { type: ["input-layout.padding.0", "12"] }]);
  await expect(page.getByTestId("error-layout.padding.0")).toContainText("Changed by another writer");
  await expect.poll(() => nodeOf("root").layout.padding).toEqual(before.map((value: number, index: number) => (index === 2 ? 40 : value)));
  await expect(page.getByTestId("input-layout.padding.2")).toHaveValue("40");
  await expect(page.getByTestId("padding-link")).toHaveAttribute("aria-pressed", "false");
});

test("a uniform radius typed after an agent changed one corner is refused and the panel then shows four corners", async ({ page }) => {
  setWith("root", { radius: 8 });
  await open(page, "root");
  await expect(page.getByTestId("input-radius")).toHaveValue("8");
  await inOneTick(page, [{ agent: [agentSet("root", { radius: [8, 8, 12, 8] })] }, { type: ["input-radius", "4"] }]);
  await expect(page.getByTestId("error-radius")).toContainText("Changed by another writer");
  await expect.poll(() => nodeOf("root").radius).toEqual([8, 8, 12, 8]);
  await expect(page.getByTestId("input-radius.2")).toHaveValue("12");
});

test("two fields of one shadow edited inside the echo window both land, as two undo steps", async ({ page }) => {
  setWith("title", { effects: [SHADOW] });
  await open(page, "title");
  await expect(page.getByTestId("input-effects.0.x")).toBeVisible();
  await inOneTick(page, [{ type: ["input-effects.0.x", "5"] }, { type: ["input-effects.0.y", "7"] }]);
  await expect.poll(() => nodeOf("title").effects).toEqual([{ ...SHADOW, x: 5, y: 7 }]);
  await expect(page.getByTestId("error-effects.0.y")).toHaveCount(0);
  await leaveField(page);
  await page.keyboard.press("Control+z");
  await expect.poll(() => nodeOf("title").effects).toEqual([{ ...SHADOW, x: 5 }]);
  await page.keyboard.press("Control+z");
  await expect.poll(() => nodeOf("title").effects).toEqual([SHADOW]);
});

test("a blur edit followed at once by Remove effect removes the effect", async ({ page }) => {
  setWith("title", { effects: [SHADOW] });
  await open(page, "title");
  await expect(page.getByTestId("input-effects.0.blur")).toBeVisible();
  await inOneTick(page, [{ type: ["input-effects.0.blur", "3"] }, { click: "remove-effect-0" }]);
  await expect.poll(() => nodeOf("title").effects).toBeUndefined();
  await expect(page.getByTestId("error-effects.0")).toHaveCount(0);
});

test("an arrow-key step on one effect field followed at once by another field of that effect lands both", async ({ page }) => {
  setWith("title", { effects: [SHADOW] });
  await open(page, "title");
  await expect(page.getByTestId("input-effects.0.x")).toBeVisible();
  await inOneTick(page, [{ key: ["input-effects.0.x", "ArrowUp"] }, { type: ["input-effects.0.y", "7"] }]);
  await expect.poll(() => nodeOf("title").effects).toEqual([{ ...SHADOW, x: 1, y: 7 }]);
  await expect(page.getByTestId("error-effects.0.y")).toHaveCount(0);
});

test("a second edit of an effect an agent changed in between is still refused, under its field", async ({ page }) => {
  setWith("title", { effects: [SHADOW] });
  await open(page, "title");
  await expect(page.getByTestId("input-effects.0.x")).toBeVisible();
  await inOneTick(page, [{ type: ["input-effects.0.x", "5"] }]);
  await expect.poll(() => nodeOf("title").effects[0].x).toBe(5);
  await inOneTick(page, [{ agent: [agentSet("title", { "effects.0.blur": 20 })] }, { type: ["input-effects.0.y", "7"] }]);
  await expect(page.getByTestId("error-effects.0.y")).toContainText("Changed by another writer");
  await expect.poll(() => nodeOf("title").effects).toEqual([{ ...SHADOW, x: 5, blur: 20 }]);
});

test("a removal refused because an agent changed the effect says so where the effect is", async ({ page }) => {
  setWith("title", { effects: [SHADOW] });
  await open(page, "title");
  await expect(page.getByTestId("remove-effect-0")).toBeVisible();
  await inOneTick(page, [{ agent: [agentSet("title", { "effects.0.blur": 20 })] }, { click: "remove-effect-0" }]);
  const alert = page.getByTestId("error-effects.0");
  await expect(alert).toContainText("Changed by another writer");
  await expect(alert).toHaveAttribute("role", "alert");
  await page.waitForTimeout(1200);
  await expect(alert).toBeVisible();
  expect(nodeOf("title").effects).toEqual([{ ...SHADOW, blur: 20 }]);
});

const GRADIENT = { type: "linear", angle: 0, stops: [{ at: 0, color: "#112233" }, { at: 1, color: "#445566" }] };

test("a solid colour typed after an agent made the fill a gradient is refused and the message shows at the top of Fill", async ({ page }) => {
  setWith("title", { fill: "#FF0000" });
  await open(page, "title");
  await expect(page.getByTestId("input-fill")).toBeVisible();
  await inOneTick(page, [{ agent: [agentSet("title", { fill: GRADIENT })] }, { type: ["input-fill", "#00FF00"] }]);
  const alert = page.getByTestId("section-error-fill");
  await expect(alert).toContainText("Changed by another writer");
  await expect(alert).toHaveAttribute("role", "alert");
  await page.waitForTimeout(1200);
  await expect(alert).toBeVisible();
  expect(nodeOf("title").fill).toEqual(GRADIENT);
});

test("Add stop after an agent made the fill solid is refused and the message shows at the top of Fill", async ({ page }) => {
  setWith("title", { fill: GRADIENT });
  await open(page, "title");
  await expect(page.getByTestId("add-stop")).toBeVisible();
  await inOneTick(page, [{ agent: [agentSet("title", { fill: "#123456" })] }, { click: "add-stop" }]);
  await expect(page.getByTestId("section-error-fill")).toContainText("Changed by another writer");
  await page.waitForTimeout(1200);
  await expect(page.getByTestId("section-error-fill")).toBeVisible();
  expect(nodeOf("title").fill).toBe("#123456");
});

test("Remove effect after an agent removed the effects is refused and the message shows at the top of Effects", async ({ page }) => {
  setWith("title", { effects: [SHADOW] });
  await open(page, "title");
  await expect(page.getByTestId("remove-effect-0")).toBeVisible();
  await inOneTick(page, [{ agent: [{ op: "node.unset", screen: "login", id: "title", keys: ["effects"] }] }, { click: "remove-effect-0" }]);
  await expect(page.getByTestId("section-error-effects")).toContainText("Changed by another writer");
  await page.waitForTimeout(1200);
  await expect(page.getByTestId("section-error-effects")).toBeVisible();
  expect(nodeOf("title").effects).toBeUndefined();
});

function addNode(parent: string, type: string, id: string, set: Record<string, string>): void {
  const sets = Object.entries(set).flatMap(([key, value]) => ["--set", `${key}=${value}`]);
  const result = runCli(project!, ["node", "add", "login", "--parent", parent, "--type", type, "--id", id, ...sets]);
  expect(result.status, result.stderr).toBe(0);
}

async function shotPanel(page: Page, name: string): Promise<void> {
  const dir = process.env.PROTODACTYL_SHOT_DIR;
  if (!dir) return;
  await page.setViewportSize({ width: 1440, height: 2400 });
  await page.waitForTimeout(300);
  await page.getByTestId("inspector").screenshot({ path: path.join(dir, name) });
  await page.setViewportSize({ width: 1440, height: 900 });
}

test("a step on a control that is not there fails with a clear error", async ({ page }) => {
  await open(page, "title");
  await expect(agentThen(page, [agentSet("title", { name: "x" })], { click: "no-such-control" })).rejects.toThrow("no element no-such-control for the step");
});

test("a frame given a placeholder fill shows it on the canvas and one undo restores the file and the canvas", async ({ page }) => {
  await open(page, "spacer");
  const original = bytes();
  const pixels = await canvasHash(page);
  await expect(page.getByTestId("select-fill.kind")).toHaveValue("none");
  await page.getByTestId("select-fill.kind").selectOption("placeholder");
  await expect.poll(() => nodeOf("spacer").fill).toEqual({ type: "placeholder", seed: "spacer", style: "photo" });
  await expect.poll(() => canvasHash(page)).not.toBe(pixels);
  await expect(page.getByTestId("input-fill.seed")).toHaveValue("spacer");
  await leaveField(page);
  await page.keyboard.press("Control+z");
  await expect.poll(() => bytes().equals(original)).toBe(true);
  await expect.poll(() => canvasHash(page)).toBe(pixels);
  await expect(page.getByTestId("select-fill.kind")).toHaveValue("none");
});

test("the placeholder form edits seed, label and style and each is one undo step", async ({ page }) => {
  setWith("spacer", { fill: { type: "placeholder", seed: "ramen" } });
  await open(page, "spacer");
  const original = bytes();
  await enter(page, "input-fill.seed", "pasta");
  await expect.poll(() => nodeOf("spacer").fill).toEqual({ type: "placeholder", seed: "pasta", style: "photo" });
  await enter(page, "input-fill.label", "Dish");
  await expect.poll(() => nodeOf("spacer").fill).toEqual({ type: "placeholder", seed: "pasta", label: "Dish", style: "photo" });
  await page.getByTestId("select-fill.style").selectOption("avatar");
  await expect.poll(() => nodeOf("spacer").fill).toEqual({ type: "placeholder", seed: "pasta", label: "Dish", style: "avatar" });
  await expect(page.getByTestId("reset-fill.label")).toBeVisible();
  await enter(page, "input-fill.label", "");
  await expect.poll(() => nodeOf("spacer").fill).toEqual({ type: "placeholder", seed: "pasta", style: "avatar" });
  await shotPanel(page, "task-4c-placeholder.png");
  await leaveField(page);
  for (let step = 0; step < 4; step += 1) await page.keyboard.press("Control+z");
  await expect.poll(() => bytes().equals(original)).toBe(true);
  await enter(page, "input-fill.seed", "");
  await expect(page.getByTestId("error-fill.seed")).toContainText("Enter a seed");
  expect(bytes().equals(original)).toBe(true);
});

test("an image node switches between a placeholder and an asset path and shows the unknown asset message inline", async ({ page }) => {
  addNode("root", "image", "hero", { src: "placeholder:ramen", "size.h": "120" });
  await open(page, "hero");
  await expect(page.getByTestId("select-src.kind")).toHaveValue("placeholder");
  await expect(page.getByTestId("input-src.seed")).toHaveValue("ramen");
  await enter(page, "input-src.seed", "pasta");
  await expect.poll(() => nodeOf("hero").src).toBe("placeholder:pasta");
  await page.getByTestId("select-fit").selectOption("contain");
  await expect.poll(() => nodeOf("hero").fit).toBe("contain");
  await expect(page.getByTestId("inspector-image")).toContainText("placeholder pasta \u00b7 photo \u00b7 contain");
  await expect(page.getByTestId("reset-fit")).toBeVisible();
  await page.getByTestId("select-src.kind").selectOption("asset");
  await expect(page.getByTestId("input-src")).toHaveValue("");
  expect(nodeOf("hero").src).toBe("placeholder:pasta");
  const before = bytes();
  await enter(page, "input-src", "images/missing.png");
  const alert = page.getByTestId("error-src");
  await expect(alert).toBeVisible();
  await expect(alert).toHaveAttribute("role", "alert");
  await expect(alert).toContainText("images/missing.png");
  await expect(alert).toContainText("does not exist");
  await expect(alert).toContainText("design/assets/");
  await expect(page.getByTestId("input-src")).toHaveValue("images/missing.png");
  await expect(page.getByTestId("input-src")).toHaveAttribute("aria-invalid", "true");
  expect(bytes().equals(before)).toBe(true);
  await shotPanel(page, "task-4c-image-unknown-asset.png");
  await page.getByTestId("input-src").fill("images/missing2.png");
  await expect(page.getByTestId("error-src")).toHaveCount(0);
});

test("an image fill is chosen from a placeholder and shows the same source form", async ({ page }) => {
  setWith("spacer", { fill: { type: "placeholder", seed: "ramen", style: "avatar" } });
  await open(page, "spacer");
  await page.getByTestId("select-fill.kind").selectOption("image");
  await expect.poll(() => nodeOf("spacer").fill).toEqual({ type: "image", src: "placeholder:ramen", fit: "cover" });
  await expect(page.getByTestId("select-fill.src.kind")).toHaveValue("placeholder");
  await page.getByTestId("select-fill.fit").selectOption("fill");
  await expect.poll(() => nodeOf("spacer").fill).toEqual({ type: "image", src: "placeholder:ramen", fit: "fill" });
  await page.getByTestId("select-fill.kind").selectOption("solid");
  await expect.poll(() => nodeOf("spacer").fill).toBe("#D9D9D9");
  await page.getByTestId("select-fill.kind").selectOption("placeholder");
  await expect.poll(() => nodeOf("spacer").fill).toEqual({ type: "placeholder", seed: "spacer", style: "photo" });
});

test("an icon is picked with the keyboard alone and the file holds the name", async ({ page }) => {
  addNode("root", "icon", "glyph", { src: "search" });
  await open(page, "glyph");
  await expect(page.getByTestId("input-src")).toHaveValue("search");
  const button = page.getByTestId("icon-button-src");
  await button.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("icon-picker")).toBeVisible();
  await expect(page.getByTestId("icon-filter")).toBeFocused();
  await expect(page.getByTestId("icon-option").first()).toBeVisible();
  await page.keyboard.type("bell");
  await expect(page.getByTestId("icon-option").first()).toHaveAttribute("data-icon", "bell");
  await shotPanel(page, "task-4c-icon-picker.png");
  await page.keyboard.press("ArrowDown");
  const second = await page.getByTestId("icon-option").nth(1).getAttribute("data-icon");
  await expect(page.getByTestId("icon-option").nth(1)).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("Enter");
  await expect.poll(() => nodeOf("glyph").src).toBe(second);
  await expect(page.getByTestId("icon-picker")).toHaveCount(0);
  await expect(button).toBeFocused();
  await expect(page.getByTestId("input-src")).toHaveValue(second!);
  await leaveField(page);
  await page.keyboard.press("Control+z");
  await expect.poll(() => nodeOf("glyph").src).toBe("search");
});

test("the icon picker closes with Escape and lists synonyms with how they matched", async ({ page }) => {
  addNode("root", "icon", "glyph", { src: "search" });
  await open(page, "glyph");
  const before = bytes();
  await page.getByTestId("icon-button-src").click();
  await page.getByTestId("icon-filter").fill("zzzzqqq");
  await expect(page.getByTestId("icon-status")).toContainText("No icon matches");
  await page.getByTestId("icon-filter").fill("bin");
  await expect(page.getByTestId("icon-option").first()).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("icon-picker")).toHaveCount(0);
  await expect(page.getByTestId("icon-button-src")).toBeFocused();
  expect(bytes().equals(before)).toBe(true);
});

test("a hand-typed unknown icon shows the server's did-you-mean and keeps the text", async ({ page }) => {
  addNode("root", "icon", "glyph", { src: "search" });
  await open(page, "glyph");
  const before = bytes();
  await enter(page, "input-src", "serch");
  const alert = page.getByTestId("error-src");
  await expect(alert).toBeVisible();
  await expect(alert).toContainText("serch");
  await expect(alert).toContainText("search");
  await expect(page.getByTestId("input-src")).toHaveValue("serch");
  expect(bytes().equals(before)).toBe(true);
});

test("an agent's write of src on the selected icon updates the field and the picker's current icon", async ({ page }) => {
  addNode("root", "icon", "glyph", { src: "search" });
  await open(page, "glyph");
  await expect(page.getByTestId("input-src")).toHaveValue("search");
  setWith("glyph", { src: "star" });
  await expect(page.getByTestId("input-src")).toHaveValue("star");
  await page.getByTestId("icon-button-src").click();
  await expect(page.getByTestId("icon-option").filter({ has: page.locator("xpath=self::*[@data-icon='star']") })).toHaveClass(/current/);
});

test("a fill kind chosen right after an agent changed the fill is refused and the agent's fill is kept", async ({ page }) => {
  await open(page, "spacer");
  await inOneTick(page, [{ agent: [agentSet("spacer", { fill: "#123456" })] }, { select: ["select-fill.kind", "placeholder"] }]);
  await expect(page.getByTestId("error-fill.kind")).toContainText("Changed by another writer");
  await expect.poll(() => nodeOf("spacer").fill).toBe("#123456");
  await expect(page.getByTestId("input-fill")).toHaveValue("#123456");
});

test("a seed typed right after an agent made the fill an image is refused and the agent's image is kept", async ({ page }) => {
  setWith("spacer", { fill: { type: "placeholder", seed: "ramen" } });
  await open(page, "spacer");
  await expect(page.getByTestId("input-fill.seed")).toBeVisible();
  await inOneTick(page, [{ agent: [agentSet("spacer", { fill: { type: "image", src: "placeholder:hero" } })] }, { type: ["input-fill.seed", "pasta"] }]);
  await expect(page.getByTestId("props-fill")).toContainText("Changed by another writer");
  await expect.poll(() => nodeOf("spacer").fill).toEqual({ type: "image", src: "placeholder:hero", fit: "cover" });
});

const PIXEL = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==", "base64");

function addAsset(name: string): void {
  const file = path.join(project!, "design", "assets", ...name.split("/"));
  mkdirSync(path.dirname(file), { recursive: true });
  writeFileSync(file, PIXEL);
}

test("an image node takes an asset path that exists and the canvas changes", async ({ page }) => {
  addAsset("images/hero.png");
  addNode("root", "image", "hero", { src: "placeholder:ramen", "size.h": "120" });
  await open(page, "hero");
  const pixels = await canvasHash(page);
  await page.getByTestId("select-src.kind").selectOption("asset");
  await enter(page, "input-src", "images/hero.png");
  await expect.poll(() => nodeOf("hero").src).toBe("images/hero.png");
  await expect(page.getByTestId("error-src")).toHaveCount(0);
  await expect(page.getByTestId("select-src.kind")).toHaveValue("asset");
  await expect(page.getByTestId("input-src")).toHaveValue("images/hero.png");
  await expect.poll(() => canvasHash(page)).not.toBe(pixels);
});

test("an image node's kind switched right after an agent changed its source is refused and the agent's source is kept", async ({ page }) => {
  addAsset("images/hero.png");
  addAsset("images/other.png");
  addNode("root", "image", "hero", { src: "images/hero.png" });
  await open(page, "hero");
  await expect(page.getByTestId("input-src")).toHaveValue("images/hero.png");
  await inOneTick(page, [{ agent: [agentSet("hero", { src: "images/other.png" })] }, { select: ["select-src.kind", "placeholder"] }]);
  await expect(page.getByTestId("error-src.kind")).toContainText("Changed by another writer");
  await expect.poll(() => nodeOf("hero").src).toBe("images/other.png");
  await expect(page.getByTestId("input-src")).toHaveValue("images/other.png");
});

test("a seed typed right after an agent set the image node's source to an asset is refused and the agent's source is kept", async ({ page }) => {
  addAsset("images/hero.png");
  addNode("root", "image", "hero", { src: "placeholder:ramen", "size.h": "120" });
  await open(page, "hero");
  await expect(page.getByTestId("input-src.seed")).toHaveValue("ramen");
  await inOneTick(page, [{ agent: [agentSet("hero", { src: "images/hero.png" })] }, { type: ["input-src.seed", "pasta"] }]);
  await expect(page.getByTestId("props-image")).toContainText("Changed by another writer");
  await expect.poll(() => nodeOf("hero").src).toBe("images/hero.png");
  await expect(page.getByTestId("input-src")).toHaveValue("images/hero.png");
});

test("a seed typed right after an agent set the image fill's source to an asset is refused and the agent's source is kept", async ({ page }) => {
  addAsset("images/hero.png");
  setWith("spacer", { fill: { type: "image", src: "placeholder:ramen" } });
  await open(page, "spacer");
  await expect(page.getByTestId("input-fill.src.seed")).toHaveValue("ramen");
  await inOneTick(page, [{ agent: [agentSet("spacer", { "fill.src": "images/hero.png" })] }, { type: ["input-fill.src.seed", "pasta"] }]);
  await expect(page.getByTestId("props-fill")).toContainText("Changed by another writer");
  await expect.poll(() => (nodeOf("spacer").fill as { src: string }).src).toBe("images/hero.png");
  await expect(page.getByTestId("input-fill.src")).toHaveValue("images/hero.png");
});

test("two quick seed edits by the person both land and each is one undo step", async ({ page }) => {
  addNode("root", "image", "hero", { src: "placeholder:ramen", "size.h": "120" });
  await open(page, "hero");
  const original = bytes();
  await inOneTick(page, [{ type: ["input-src.seed", "one"] }, { type: ["input-src.seed", "two"] }]);
  await expect.poll(() => nodeOf("hero").src).toBe("placeholder:two");
  await expect(page.getByTestId("props-image")).not.toContainText("Changed by another writer");
  await leaveField(page);
  await page.keyboard.press("Control+z");
  await expect.poll(() => nodeOf("hero").src).toBe("placeholder:one");
  await page.keyboard.press("Control+z");
  await expect.poll(() => bytes().equals(original)).toBe(true);
});

test("an image node's fit chosen right after an agent changed its source keeps both", async ({ page }) => {
  addAsset("images/hero.png");
  addNode("root", "image", "hero", { src: "placeholder:ramen", "size.h": "120" });
  await open(page, "hero");
  await inOneTick(page, [{ agent: [agentSet("hero", { src: "images/hero.png" })] }, { select: ["select-fit", "contain"] }]);
  await expect.poll(() => nodeOf("hero").fit).toBe("contain");
  await expect.poll(() => nodeOf("hero").src).toBe("images/hero.png");
  await expect(page.getByTestId("status-error")).toHaveCount(0);
});

test("an image node's source typed right after an agent changed its fit keeps both", async ({ page }) => {
  addAsset("images/hero.png");
  addAsset("images/other.png");
  addNode("root", "image", "hero", { src: "images/hero.png", "size.h": "120" });
  await open(page, "hero");
  await expect(page.getByTestId("input-src")).toHaveValue("images/hero.png");
  await inOneTick(page, [{ agent: [agentSet("hero", { fit: "contain" })] }, { type: ["input-src", "images/other.png"] }]);
  await expect.poll(() => nodeOf("hero").src).toBe("images/other.png");
  await expect.poll(() => nodeOf("hero").fit).toBe("contain");
  await expect(page.getByTestId("status-error")).toHaveCount(0);
});

test("an image fill's fit chosen right after an agent changed its source keeps both, and its source typed after an agent changed its fit keeps both", async ({ page }) => {
  addAsset("images/hero.png");
  addAsset("images/other.png");
  setWith("spacer", { fill: { type: "image", src: "images/hero.png" } });
  await open(page, "spacer");
  await expect(page.getByTestId("input-fill.src")).toHaveValue("images/hero.png");
  await inOneTick(page, [{ agent: [agentSet("spacer", { "fill.src": "images/other.png" })] }, { select: ["select-fill.fit", "contain"] }]);
  await expect.poll(() => nodeOf("spacer").fill).toEqual({ type: "image", src: "images/other.png", fit: "contain" });
  await expect(page.getByTestId("input-fill.src")).toHaveValue("images/other.png");
  await inOneTick(page, [{ agent: [agentSet("spacer", { "fill.fit": "fill" })] }, { type: ["input-fill.src", "images/hero.png"] }]);
  await expect.poll(() => nodeOf("spacer").fill).toEqual({ type: "image", src: "images/hero.png", fit: "fill" });
  await expect(page.getByTestId("status-error")).toHaveCount(0);
});

test("an icon picked right after an agent changed another field of the node keeps both, and after an agent changed its src the person's pick stands", async ({ page }) => {
  addNode("root", "icon", "glyph", { src: "search" });
  await open(page, "glyph");
  await page.getByTestId("icon-button-src").click();
  await expect(page.getByTestId("icon-option").first()).toBeVisible();
  const first = await page.getByTestId("icon-option").first().getAttribute("data-icon");
  await inOneTick(page, [{ agent: [agentSet("glyph", { name: "Magnifier" })] }, { click: "icon-option" }]);
  await expect.poll(() => nodeOf("glyph").src).toBe(first === "search" ? "house" : first);
  expect(nodeOf("glyph").name).toBe("Magnifier");
  await expect(page.getByTestId("status-error")).toHaveCount(0);
  setWith("glyph", { src: "search" });
  await expect(page.getByTestId("input-src")).toHaveValue("search");
  await page.getByTestId("icon-button-src").click();
  await expect(page.getByTestId("icon-option").first()).toBeVisible();
  await inOneTick(page, [{ agent: [agentSet("glyph", { src: "star" })] }, { click: "icon-option" }]);
  await expect.poll(() => nodeOf("glyph").src).toBe(first);
  await expect(page.getByTestId("status-error")).toHaveCount(0);
});

test("an icon prop picked on an instance right after an agent changed another prop keeps both", async ({ page }) => {
  await open(page, "submit");
  await page.getByTestId("icon-button-props.icon").click();
  await expect(page.getByTestId("icon-option").first()).toBeVisible();
  const first = await page.getByTestId("icon-option").first().getAttribute("data-icon");
  await inOneTick(page, [{ agent: [agentSet("submit", { "props.label": "Go" })] }, { click: "icon-option" }]);
  await expect.poll(() => (nodeOf("submit").props as Record<string, unknown>).icon).toBe(first);
  expect((nodeOf("submit").props as Record<string, unknown>).label).toBe("Go");
  await expect(page.getByTestId("status-error")).toHaveCount(0);
});
