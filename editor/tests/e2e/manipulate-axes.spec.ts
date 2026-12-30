import { expect, test, type Page } from "@playwright/test";
import { cleanup, copyFixture, startServer, type RunningServer } from "./support/server";
import {
  at,
  boxOf,
  bytesOf,
  centre,
  childIds,
  cli,
  dragBetween,
  handleCentre,
  holdSocket,
  nodeIn,
  openLogin,
  renderedBox,
  rowCentre,
  seedShapes,
  seedStretched,
  watchPosts,
  zoomOf,
  type Post,
  withoutFrame,
} from "./support/manipulate";

let server: RunningServer | null = null;
let project: string | null = null;

test.beforeEach(async () => {
  project = copyFixture("basic");
  seedShapes(project);
  seedStretched(project);
  for (const [id, x, size] of [
    ["sz-none", 4, null],
    ["sz-w", 120, { w: 100 }],
    ["sz-wh", 236, { w: 100, h: 40 }],
  ] as const) {
    const set = ["--set", "text=Resize me", "--set", "style={type.headline}", "--set", `position={"x":${x},"y":118}`];
    if (size) set.push("--set", `size=${JSON.stringify(size)}`);
    cli(project, ["node", "add", "login", "--parent", "canvas-box", "--type", "text", "--id", id, ...set]);
  }
  server = await startServer(project);
});

test.afterEach(() => {
  cleanup(server, project);
  server = null;
  project = null;
});

const url = () => server!.url;
const proj = () => project!;

const STRETCH_X = "This layer stretches left to right. Change its constraint to move it sideways.";
const STRETCH_Y = "This layer stretches top to bottom. Change its constraint to move it up or down.";

async function open(page: Page) {
  const posts = watchPosts(page);
  await openLogin(page, url());
  await withoutFrame(page);
  return posts;
}

async function outline(page: Page) {
  const box = await page.getByTestId("outline-selected").boundingBox();
  if (!box) throw new Error("no outline");
  return box;
}

async function answered(posts: Post[], count: number) {
  await expect.poll(() => posts.map((post) => post.status)).toEqual(Array(count).fill(200));
}

async function settle(page: Page) {
  await page.waitForTimeout(500);
}

async function nudgeOn(page: Page, id: string, key: string) {
  const box = await boxOf(page, id);
  await page.mouse.click(centre(box).x, centre(box).y);
  await page.keyboard.press(key);
}

test("a sideways move of a layer stretched left to right writes nothing, shows no movement and says why", async ({ page }) => {
  const posts = await open(page);
  const before = await boxOf(page, "bar");
  const z = await zoomOf(page);
  const original = bytesOf(proj());
  await dragBetween(page, centre(before), { x: centre(before).x + 40 * z, y: centre(before).y }, {
    release: false,
    hold: async () => {
      const mid = await outline(page);
      expect(mid.x).toBeCloseTo(before.x, 0);
      expect(mid.width).toBeCloseTo(before.width, 0);
    },
  });
  await page.mouse.up();
  await expect(page.getByTestId("canvas-alert-text")).toHaveText(STRETCH_X);
  await settle(page);
  expect(posts).toHaveLength(0);
  expect(bytesOf(proj()).equals(original)).toBe(true);
});

test("a diagonal move of a layer stretched left to right writes only the vertical position", async ({ page }) => {
  const posts = await open(page);
  const before = await boxOf(page, "bar");
  const z = await zoomOf(page);
  await dragBetween(page, centre(before), { x: centre(before).x + 40 * z, y: centre(before).y + 30 * z }, {
    release: false,
    hold: async () => {
      const mid = await outline(page);
      expect(mid.x).toBeCloseTo(before.x, 0);
      expect(mid.width).toBeCloseTo(before.width, 0);
      expect(mid.y).toBeGreaterThan(before.y + 5);
    },
  });
  await page.mouse.up();
  await answered(posts, 1);
  expect(posts[0].keys).toEqual(["position.y"]);
  const bar = nodeIn(proj(), "bar")!;
  expect(bar.position.x).toBe(80);
  expect(bar.position.y).toBeGreaterThan(20);
  expect(bar.size).toEqual({ h: 24 });
  await expect(page.getByTestId("canvas-alert-text")).toHaveText(STRETCH_X);
});

test("a vertical move of a layer stretched top to bottom writes nothing; a diagonal one writes only the horizontal position", async ({ page }) => {
  const posts = await open(page);
  const before = await boxOf(page, "tall");
  const z = await zoomOf(page);
  const original = bytesOf(proj());
  await dragBetween(page, centre(before), { x: centre(before).x, y: centre(before).y + 30 * z });
  await expect(page.getByTestId("canvas-alert-text")).toHaveText(STRETCH_Y);
  await settle(page);
  expect(posts).toHaveLength(0);
  expect(bytesOf(proj()).equals(original)).toBe(true);
  await dragBetween(page, centre(before), { x: centre(before).x + 40 * z, y: centre(before).y + 30 * z });
  await answered(posts, 1);
  expect(posts[0].keys).toEqual(["position.x"]);
  const tall = nodeIn(proj(), "tall")!;
  expect(tall.position.y).toBe(60);
  expect(tall.position.x).toBeGreaterThan(70);
  expect(tall.size).toEqual({ w: 30 });
});

test("arrow keys on a stretched axis write nothing and say why; the other axis moves by one", async ({ page }) => {
  const posts = await open(page);
  const original = bytesOf(proj());
  await nudgeOn(page, "bar", "ArrowRight");
  await expect(page.getByTestId("canvas-alert-text")).toHaveText(STRETCH_X);
  await settle(page);
  expect(posts).toHaveLength(0);
  expect(bytesOf(proj()).equals(original)).toBe(true);
  await page.keyboard.press("ArrowDown");
  await answered(posts, 1);
  expect(posts[0].keys).toEqual(["position.y"]);
  expect(nodeIn(proj(), "bar")!.position).toEqual({ x: 80, y: 21 });

  await nudgeOn(page, "tall", "ArrowDown");
  await expect(page.getByTestId("canvas-alert-text")).toHaveText(STRETCH_Y);
  await settle(page);
  expect(posts).toHaveLength(1);
  await page.keyboard.press("ArrowRight");
  await answered(posts, 2);
  expect(posts[1].keys).toEqual(["position.x"]);
  expect(nodeIn(proj(), "tall")!.position).toEqual({ x: 71, y: 60 });
});

const STRETCHED_HANDLES: Array<[string, string, number, string, "x" | "y", number, number]> = [];
for (const [id, axis, was, dirs] of [
  ["bar", "x", 80, ["e", "w"]],
  ["tall", "y", 60, ["s", "n"]],
] as const) {
  for (const dir of dirs) {
    const outward = dir === "e" || dir === "s" ? 1 : -1;
    STRETCHED_HANDLES.push([id, dir, outward, "out 30", axis, was, 30]);
    STRETCHED_HANDLES.push([id, dir, outward, "in 20", axis, was, -20]);
    STRETCHED_HANDLES.push([id, dir, outward, "far out", axis, was, 300]);
    STRETCHED_HANDLES.push([id, dir, outward, "far in", axis, was, -300]);
  }
}

for (const [id, dir, outward, label, axis, was, by] of STRETCHED_HANDLES) {
  test(`${dir} handle of ${id}, ${label}: the same mirrored inset as the opposite handle, never collapsed`, async ({ page }) => {
    const posts = await open(page);
    await boxOf(page, id);
    const z = await zoomOf(page);
    const parentSpan = renderedBox(proj(), "canvas-box")[axis === "x" ? 2 : 3];
    const original = bytesOf(proj());
    const start = await handleCentre(page, dir);
    const distance = by * z * outward;
    const to = axis === "x" ? { x: start.x + distance, y: start.y } : { x: start.x, y: start.y + distance };
    let mid: { width: number; height: number } | null = null;
    await dragBetween(page, start, to, {
      release: false,
      hold: async () => {
        mid = await outline(page);
      },
    });
    await page.mouse.up();
    const widest = Math.floor((parentSpan - 1) / 2);
    const expected = Math.min(widest, Math.max(0, Math.round(was - by)));
    if (expected === was) {
      await settle(page);
      expect(posts).toHaveLength(0);
      expect(bytesOf(proj()).equals(original)).toBe(true);
      return;
    }
    await answered(posts, 1);
    expect(posts[0].keys).toEqual([`position.${axis}`]);
    const node = nodeIn(proj(), id)!;
    expect(node.position[axis]).toBe(expected);
    expect(node.size).toEqual(id === "bar" ? { h: 24 } : { w: 30 });
    const rendered = renderedBox(proj(), id);
    expect(rendered[axis === "x" ? 2 : 3]).toBeCloseTo(parentSpan - 2 * expected, 0);
    expect(rendered[axis === "x" ? 2 : 3]).toBeGreaterThanOrEqual(1);
    const after = await outline(page);
    expect(Math.abs(mid![axis === "x" ? "width" : "height"] - after[axis === "x" ? "width" : "height"])).toBeLessThanOrEqual(0.6);
  });
}

test("the free axis of a stretched layer resizes normally: south grows the height, north moves the top", async ({ page }) => {
  const posts = await open(page);
  await boxOf(page, "bar");
  const z = await zoomOf(page);
  const south = await handleCentre(page, "s");
  await dragBetween(page, south, { x: south.x, y: south.y + 25 * z });
  await answered(posts, 1);
  expect(posts[0].keys).toEqual(["size.h"]);
  expect(nodeIn(proj(), "bar")!.size).toEqual({ h: 49 });
  const north = await handleCentre(page, "n");
  await dragBetween(page, north, { x: north.x, y: north.y + 10 * z });
  await answered(posts, 2);
  expect(posts[1].keys).toEqual(["size.h", "position.y"]);
  expect(nodeIn(proj(), "bar")!.size).toEqual({ h: 39 });
  expect(nodeIn(proj(), "bar")!.position).toEqual({ x: 80, y: 30 });
});

const HORIZONTAL = (dir: string) => /e|w/.test(dir);
const VERTICAL = (dir: string) => /n|s/.test(dir);

for (const shape of ["sz-none", "sz-w", "sz-wh"]) {
  for (const dir of ["n", "s", "e", "w", "ne", "nw", "se", "sw"]) {
    test(`${dir} drag of ${shape} writes only the axes it drags`, async ({ page }) => {
      const posts = await open(page);
      const before = nodeIn(proj(), shape)!;
      const box = renderedBox(proj(), shape);
      await boxOf(page, shape);
      const z = await zoomOf(page);
      const start = await handleCentre(page, dir);
      const sx = dir.includes("w") ? -1 : 1;
      const sy = dir.includes("n") ? -1 : 1;
      await dragBetween(page, start, {
        x: start.x + (HORIZONTAL(dir) ? 20 * z * sx : 0),
        y: start.y + (VERTICAL(dir) ? 12 * z * sy : 0),
      });
      await answered(posts, 1);
      const after = nodeIn(proj(), shape)!;
      const sizeKeys = new Set(Object.keys(before.size ?? {}));
      if (HORIZONTAL(dir)) sizeKeys.add("w");
      if (VERTICAL(dir)) sizeKeys.add("h");
      expect(new Set(Object.keys(after.size ?? {}))).toEqual(sizeKeys);
      if (HORIZONTAL(dir)) expect(after.size.w).toBe(Math.round((before.size?.w ?? box[2]) + 20));
      else expect(after.size?.w).toBe(before.size?.w);
      if (VERTICAL(dir)) expect(after.size.h).toBe(Math.round((before.size?.h ?? box[3]) + 12));
      else expect(after.size?.h).toBe(before.size?.h);
      expect(after.position.x).toBe(dir.includes("w") ? before.position.x - 20 : before.position.x);
      expect(after.position.y).toBe(dir.includes("n") ? before.position.y - 12 : before.position.y);
      expect(after.position.absolute).toBe(before.position.absolute);
    });
  }
}

test("an east drag on a default text node leaves no height in the file", async ({ page }) => {
  const posts = await open(page);
  const box = renderedBox(proj(), "title");
  await boxOf(page, "title");
  const z = await zoomOf(page);
  const start = await handleCentre(page, "e");
  await dragBetween(page, start, { x: start.x + 30 * z, y: start.y });
  await answered(posts, 1);
  expect(posts[0].keys).toEqual(["size"]);
  expect(nodeIn(proj(), "title")!.size).toEqual({ w: Math.round(box[2] + 30) });
});

const LIMITS: Array<[string, string, number, number, Record<string, number>]> = [
  ["east drag past the minimum", "e", -40, 0, { w: 30, h: 40 }],
  ["east drag past the maximum", "e", 80, 0, { w: 60, h: 40 }],
  ["south drag past the minimum", "s", 0, -30, { w: 40, h: 35 }],
];

for (const [label, dir, dx, dy, expected] of LIMITS) {
  test(`${label} is clamped in the file, the preview and the render`, async ({ page }) => {
    const posts = await open(page);
    await boxOf(page, "limited");
    const z = await zoomOf(page);
    const start = await handleCentre(page, dir);
    let mid: { width: number; height: number } | null = null;
    await dragBetween(page, start, { x: start.x + dx * z, y: start.y + dy * z }, {
      release: false,
      hold: async () => {
        mid = await outline(page);
      },
    });
    await page.mouse.up();
    await answered(posts, 1);
    const size = nodeIn(proj(), "limited")!.size;
    expect(size).toMatchObject(expected);
    expect(size.minW).toBe(30);
    expect(size.maxW).toBe(60);
    expect(size.minH).toBe(35);
    const rendered = renderedBox(proj(), "limited");
    expect(rendered[2]).toBe(expected.w);
    expect(rendered[3]).toBe(expected.h);
    const after = await outline(page);
    expect(Math.abs(mid!.width - after.width)).toBeLessThanOrEqual(0.6);
    expect(Math.abs(mid!.height - after.height)).toBeLessThanOrEqual(0.6);
  });
}

test("a drag inward follows the pointer when the file holds a width past the maximum", async ({ page }) => {
  cli(proj(), ["node", "set", "login/limited", "size.w=90"]);
  expect(renderedBox(proj(), "limited")[2]).toBe(60);
  const posts = await open(page);
  await boxOf(page, "limited");
  const z = await zoomOf(page);
  const start = await handleCentre(page, "e");
  await dragBetween(page, start, { x: start.x - 15 * z, y: start.y });
  await answered(posts, 1);
  expect(posts[0].keys).toEqual(["size.w"]);
  expect(nodeIn(proj(), "limited")!.size.w).toBe(45);
  expect(renderedBox(proj(), "limited")[2]).toBe(45);
});

test("a stretched layer dropped into a narrow free frame keeps its width", async ({ page }) => {
  cli(proj(), ["node", "add", "login", "--parent", "root", "--type", "frame", "--id", "narrow", "--index", "3", "--set", 'layout={"mode":"none"}', "--set", 'size={"w":120,"h":60}', "--set", "fill=#E0E0F0"]);
  const posts = await open(page);
  const narrow = await boxOf(page, "narrow");
  const bar = await boxOf(page, "bar");
  await dragBetween(page, centre(bar), centre(narrow));
  await answered(posts, 1);
  expect(childIds(proj(), "narrow")).toEqual(["bar"]);
  expect(nodeIn(proj(), "bar")!.position.x).toBe(-42);
  expect(renderedBox(proj(), "bar")[2]).toBe(204);
});

function addRect(id: string, parent: string, sets: string[]) {
  cli(proj(), ["node", "add", "login", "--parent", parent, "--type", "rect", "--id", id, "--set", "fill=#996633", ...sets.flatMap((entry) => ["--set", entry])]);
}

for (const [limit, dir, by, inset, width] of [
  ["size.maxW=220", "e", 40, 72, 220],
  ["size.maxW=220", "w", -40, 72, 220],
  ["size.minW=200", "e", -200, 82, 200],
  ["size.minW=200", "w", 200, 82, 200],
] as const) {
  test(`${dir} handle of a stretched layer with ${limit} moves both edges to the limit`, async ({ page }) => {
    cli(proj(), ["node", "set", "login/bar", limit]);
    const before = renderedBox(proj(), "bar");
    const posts = await open(page);
    await boxOf(page, "bar");
    const z = await zoomOf(page);
    const start = await handleCentre(page, dir);
    let mid = 0;
    await dragBetween(page, start, { x: start.x + by * z, y: start.y }, {
      hold: async () => {
        mid = (await outline(page)).width;
      },
    });
    await answered(posts, 1);
    expect(posts[0].keys).toEqual(["position.x"]);
    expect(nodeIn(proj(), "bar")!.position.x).toBe(inset);
    const after = renderedBox(proj(), "bar");
    expect(after[2]).toBe(width);
    expect(before[0] - after[0]).toBeCloseTo(after[0] + after[2] - before[0] - before[2], 1);
    expect(Math.abs(mid - (await outline(page)).width)).toBeLessThanOrEqual(0.6);
  });
}

for (const [size, by, expected] of [
  ['size={"w":200,"h":30}', 40, 240],
  ['size={"w":"fill","h":30}', -20, 328],
] as const) {
  test(`a resize of a scale layer in auto layout with ${size} writes pixels`, async ({ page }) => {
    addRect("flowscale", "list", [size, 'constraints={"h":"scale","v":"top"}']);
    const posts = await open(page);
    await boxOf(page, "flowscale");
    const z = await zoomOf(page);
    const start = await handleCentre(page, "e");
    await dragBetween(page, start, { x: start.x + by * z, y: start.y });
    await answered(posts, 1);
    expect(nodeIn(proj(), "flowscale")!.size).toEqual({ w: expected, h: 30 });
    expect(renderedBox(proj(), "flowscale")[2]).toBe(expected);
  });
}

test("a Ctrl free move of a scale layer out of auto layout keeps its rendered size", async ({ page }) => {
  addRect("flowscale", "list", ['size={"w":100,"h":30}', 'constraints={"h":"scale","v":"top"}']);
  const before = renderedBox(proj(), "flowscale");
  const posts = await open(page);
  const box = await boxOf(page, "flowscale");
  await page.keyboard.down("Control");
  await dragBetween(page, centre(box), { x: centre(box).x + 40, y: centre(box).y - 30 });
  await page.keyboard.up("Control");
  await answered(posts, 1);
  expect(nodeIn(proj(), "flowscale")!.size).toEqual({ w: 27.47, h: 30 });
  const after = renderedBox(proj(), "flowscale");
  expect(Math.abs(after[2] - before[2])).toBeLessThanOrEqual(0.1);
  expect(after[3]).toBe(before[3]);
});

test("a scale resize re-planned over an agent's smaller share keeps a pixel", async ({ page }) => {
  addRect("share", "canvas-box", ['size={"w":50,"h":20}', 'position={"x":10,"y":135}', 'constraints={"h":"scale","v":"top"}']);
  const held = await holdSocket(page);
  const posts = await open(page);
  await boxOf(page, "share");
  const z = await zoomOf(page);
  const start = await handleCentre(page, "e");
  await dragBetween(page, start, { x: start.x - 400 * z, y: start.y }, {
    hold: async () => {
      held.hold();
      cli(proj(), ["node", "set", "login/share", "size.w=10"]);
    },
  });
  await expect.poll(() => posts.map((post) => post.status)).toEqual([409, 200]);
  held.release();
  expect(nodeIn(proj(), "share")!.size.w).toBe(0.28);
  expect(renderedBox(proj(), "share")[2]).toBeGreaterThanOrEqual(1);
});

test("a fill layer with no stored position keeps its fill when it is dragged in a free frame", async ({ page }) => {
  addRect("unplaced", "canvas-box", ['size={"w":"fill","h":14}']);
  const posts = await open(page);
  const box = await boxOf(page, "unplaced");
  const z = await zoomOf(page);
  await dragBetween(page, centre(box), { x: centre(box).x + 30 * z, y: centre(box).y + 70 * z });
  await answered(posts, 1);
  expect(posts[0].keys).toEqual(["position"]);
  const node = nodeIn(proj(), "unplaced")!;
  expect(node.size).toEqual({ w: "fill", h: 14 });
  expect(node.position.x).toBe(0);
  expect(node.position.y).toBeGreaterThan(60);
  expect(renderedBox(proj(), "unplaced")[2]).toBe(364);
  await expect(page.getByTestId("canvas-alert-text")).toHaveText("This layer fills the width. Give it a fixed width to move it sideways.");
});

for (const [id, axis, inset] of [
  ["bar", "x", -42],
  ["tall", "y", 10],
] as const) {
  test(`a Layers drag of ${id} into a small free frame keeps its size, in one undo step`, async ({ page }) => {
    cli(proj(), ["node", "add", "login", "--parent", "root", "--type", "frame", "--id", "slim", "--index", "3", "--set", 'layout={"mode":"column"}', "--set", 'size={"w":120,"h":60}']);
    cli(proj(), ["node", "add", "login", "--parent", "slim", "--type", "frame", "--id", "narrow", "--set", 'layout={"mode":"none"}', "--set", 'size={"w":"fill","h":"fill"}']);
    const original = bytesOf(proj());
    await page.setViewportSize({ width: 1440, height: 1500 });
    const posts = await open(page);
    const target = (await page.getByTestId("layer-narrow").boundingBox())!;
    await dragBetween(page, await rowCentre(page, id), at(target, 0.5, 0.5));
    await answered(posts, 1);
    expect(childIds(proj(), "narrow")).toEqual([id]);
    expect(posts[0].keys).toEqual([`position.${axis}`]);
    expect(nodeIn(proj(), id)!.position[axis]).toBe(inset);
    expect(renderedBox(proj(), id)[axis === "x" ? 2 : 3]).toBe(axis === "x" ? 204 : 40);
    await page.keyboard.press("Control+z");
    await expect.poll(() => bytesOf(proj()).equals(original)).toBe(true);
  });
}

test("a Layers drag of a stretched layer into a frame as wide as its own writes no position", async ({ page }) => {
  cli(proj(), ["node", "add", "login", "--parent", "root", "--type", "frame", "--id", "roomy", "--index", "3", "--set", 'layout={"mode":"none"}', "--set", 'size={"w":364,"h":60}']);
  await page.setViewportSize({ width: 1440, height: 1500 });
  const posts = await open(page);
  const target = (await page.getByTestId("layer-roomy").boundingBox())!;
  await dragBetween(page, await rowCentre(page, "bar"), at(target, 0.5, 0.5));
  await answered(posts, 1);
  expect(posts[0].keys).toEqual([]);
  expect(nodeIn(proj(), "bar")!.position).toEqual({ x: 80, y: 20 });
});

const SCALE = 'constraints={"h":"scale","v":"top"}';
const SCALE_Y = 'constraints={"h":"left","v":"scale"}';
const ACROSS = 'constraints={"h":"left-right","v":"top"}';
const DOWN = 'constraints={"h":"left","v":"top-bottom"}';

function freeFrame(id: string, size: Record<string, unknown>, extra: string[] = []) {
  cli(proj(), ["node", "add", "login", "--parent", "root", "--type", "frame", "--id", id, "--index", "3", "--set", 'layout={"mode":"none"}', "--set", `size=${JSON.stringify(size)}`, "--set", "fill=#E0E0F0", ...extra.flatMap((entry) => ["--set", entry])]);
}

async function layersDrop(page: Page, id: string, into: string) {
  const target = (await page.getByTestId(`layer-${into}`).boundingBox())!;
  await dragBetween(page, await rowCentre(page, id), at(target, 0.5, 0.5));
}

async function canvasDrop(page: Page, id: string, into: string) {
  const target = await boxOf(page, into);
  await dragBetween(page, centre(await boxOf(page, id)), at(target, 0.5, 0.45));
}

const KEPT: Array<{ name: string; id: string; into: string; add?: [string, string[]]; by: Array<"canvas" | "Layers">; keys: string[]; size: Record<string, unknown> | undefined }> = [
  { name: "a layer stretched left to right, free to auto", id: "bar", into: "list", by: ["canvas", "Layers"], keys: ["size.w"], size: { w: 204, h: 24 } },
  { name: "a layer stretched top to bottom, free to auto", id: "tall", into: "list", by: ["canvas", "Layers"], keys: ["size.h"], size: { w: 30, h: 40 } },
  { name: "a layer stretched both ways, free to auto", id: "moved", into: "list", add: ["canvas-box", ['position={"x":40,"y":30}', 'constraints={"h":"left-right","v":"top-bottom"}']], by: ["Layers"], keys: ["size"], size: { w: 284, h: 100 } },
  { name: "a stretched layer with a stored width, free to auto", id: "moved", into: "list", add: ["canvas-box", ['size={"w":100,"h":20}', 'position={"x":60,"y":135}', ACROSS]], by: ["canvas"], keys: ["size.w"], size: { w: 244, h: 20 } },
  { name: "a scale width, free to auto", id: "moved", into: "list", add: ["canvas-box", ['size={"w":50,"h":20}', 'position={"x":10,"y":135}', SCALE]], by: ["canvas", "Layers"], keys: ["size.w"], size: { w: 182, h: 20 } },
  { name: "a scale height, free to auto", id: "moved", into: "list", add: ["canvas-box", ['size={"w":40,"h":15}', 'position={"x":10,"y":5}', SCALE_Y]], by: ["Layers"], keys: ["size.h"], size: { w: 40, h: 24 } },
  { name: "the smallest share, free to auto", id: "moved", into: "list", add: ["canvas-box", ['size={"w":0.28,"h":20}', 'position={"x":10,"y":135}', SCALE]], by: ["Layers"], keys: ["size.w"], size: { w: 1, h: 20 } },
  { name: "a scale width, auto to free", id: "moved", into: "canvas-box", add: ["list", ['size={"w":200,"h":20}', SCALE]], by: ["canvas", "Layers"], keys: ["size.w"], size: { w: 54.95, h: 20 } },
  { name: "a stretched layer, auto to free", id: "moved", into: "canvas-box", add: ["list", ['size={"w":120,"h":20}', ACROSS]], by: ["canvas", "Layers"], keys: ["position"], size: { w: 120, h: 20 } },
  { name: "a layer stretched top to bottom, auto to free", id: "moved", into: "canvas-box", add: ["list", ['size={"w":30,"h":60}', DOWN]], by: ["canvas", "Layers"], keys: ["position"], size: { w: 30, h: 60 } },
];

for (const row of KEPT) {
  for (const by of row.by) {
    test(`${row.name}, keeps the size it had on screen: ${by} drag, undo and redo`, async ({ page }) => {
      if (row.add) addRect(row.id, row.add[0], row.add[1]);
      const original = bytesOf(proj());
      const before = renderedBox(proj(), row.id);
      await page.setViewportSize({ width: 1440, height: 1500 });
      const posts = await open(page);
      await (by === "canvas" ? canvasDrop : layersDrop)(page, row.id, row.into);
      await answered(posts, 1);
      expect(childIds(proj(), row.into)).toContain(row.id);
      const own = by === "canvas" && row.into === "canvas-box" && row.keys[0] === "size.w" ? ["position", "size.w"] : row.keys;
      expect(posts[0].keys).toEqual(own);
      expect(nodeIn(proj(), row.id)!.size).toEqual(row.size);
      const after = renderedBox(proj(), row.id);
      expect(Math.abs(after[2] - before[2])).toBeLessThanOrEqual(0.1);
      expect(Math.abs(after[3] - before[3])).toBeLessThanOrEqual(0.1);
      const moved = bytesOf(proj());
      await page.keyboard.press("Control+z");
      await expect.poll(() => bytesOf(proj()).equals(original)).toBe(true);
      await page.keyboard.press("Control+Shift+z");
      await expect.poll(() => bytesOf(proj()).equals(moved)).toBe(true);
    });
  }
}

const HUG_WIDTH = 0.02;

const REVIEWED: Array<{ name: string; by: Array<"canvas" | "Layers" | "Ctrl">; into: string; words?: boolean; seed: () => void }> = [
  {
    name: "a grid cell with only a height, grid to free",
    by: ["canvas", "Layers", "Ctrl"],
    into: "canvas-box",
    seed: () => {
      cli(proj(), ["node", "add", "login", "--parent", "root", "--type", "frame", "--id", "gr", "--index", "3", "--set", 'layout={"mode":"grid","gap":8,"columns":2}', "--set", 'size={"w":"fill","h":"hug"}']);
      addRect("moved", "gr", ['size={"h":40}']);
      addRect("beside", "gr", ['size={"h":40}']);
    },
  },
  {
    name: "a divider with only a height, stretch column to free",
    by: ["canvas", "Layers", "Ctrl"],
    into: "canvas-box",
    seed: () => {
      cli(proj(), ["node", "set", "login/list", "layout.align=stretch"]);
      addRect("moved", "list", ['size={"h":12}']);
    },
  },
  {
    name: "a hugging frame with a label, stretch column to free",
    by: ["canvas", "Layers"],
    into: "canvas-box",
    seed: () => {
      cli(proj(), ["node", "set", "login/list", "layout.align=stretch"]);
      cli(proj(), ["node", "add", "login", "--parent", "list", "--type", "frame", "--id", "moved", "--set", 'layout={"mode":"row","padding":[8,8,8,8]}']);
      cli(proj(), ["node", "add", "login", "--parent", "moved", "--type", "text", "--id", "label", "--set", "text=Continue"]);
    },
  },
  {
    name: "a hugging text stretched left to right, column to free",
    by: ["canvas", "Layers"],
    into: "canvas-box",
    words: true,
    seed: () => cli(proj(), ["node", "add", "login", "--parent", "list", "--type", "text", "--id", "moved", "--set", "text=Welcome home", "--set", "style={type.headline}", "--set", ACROSS]),
  },
  {
    name: "a layer that fills the height of a row, row to a hugging column",
    by: ["canvas", "Layers"],
    into: "list",
    seed: () => {
      cli(proj(), ["node", "add", "login", "--parent", "root", "--type", "frame", "--id", "tray", "--index", "3", "--set", 'layout={"mode":"row"}', "--set", 'size={"w":"fill","h":50}']);
      addRect("moved", "tray", ['size={"w":60,"h":"fill"}']);
    },
  },
];

for (const row of REVIEWED) {
  for (const by of row.by) {
    test(`${row.name}, keeps the size it had on screen: ${by} drag and undo`, async ({ page }) => {
      row.seed();
      const original = bytesOf(proj());
      const before = renderedBox(proj(), "moved");
      expect(before[2]).toBeGreaterThan(50);
      await page.setViewportSize({ width: 1440, height: 1500 });
      const posts = await open(page);
      if (by === "Layers") await layersDrop(page, "moved", row.into);
      else {
        if (by === "Ctrl") await page.keyboard.down("Control");
        await canvasDrop(page, "moved", row.into);
        await page.keyboard.up("Control");
      }
      await answered(posts, 1);
      expect(childIds(proj(), row.into)).toContain("moved");
      const after = renderedBox(proj(), "moved");
      expect(Math.abs(after[3] - before[3])).toBeLessThanOrEqual(0.5);
      if (row.words) expect(after[2]).toBeGreaterThanOrEqual(before[2] - HUG_WIDTH);
      expect(Math.abs(after[2] - before[2])).toBeLessThanOrEqual(row.words ? 1 + HUG_WIDTH : 0.5);
      await page.keyboard.press("Control+z");
      await expect.poll(() => bytesOf(proj()).equals(original)).toBe(true);
    });
  }
}

test("Escape cancels a Ctrl move while Ctrl is still held", async ({ page }) => {
  const original = bytesOf(proj());
  const posts = await open(page);
  const from = centre(await boxOf(page, "b"));
  await page.keyboard.down("Control");
  await dragBetween(page, from, { x: from.x + 30, y: from.y + 20 }, { release: false, hold: () => page.keyboard.press("Escape") });
  await page.mouse.up();
  await page.keyboard.up("Control");
  await settle(page);
  expect(posts).toHaveLength(0);
  expect(bytesOf(proj()).equals(original)).toBe(true);
});

test("a Ctrl move of a divider inside its own column keeps its width", async ({ page }) => {
  cli(proj(), ["node", "set", "login/list", "layout.align=stretch"]);
  addRect("moved", "list", ['size={"h":12}']);
  const before = renderedBox(proj(), "moved");
  const posts = await open(page);
  const from = centre(await boxOf(page, "moved"));
  await page.keyboard.down("Control");
  await dragBetween(page, from, { x: from.x + 20, y: from.y - 15 });
  await page.keyboard.up("Control");
  await answered(posts, 1);
  expect(renderedBox(proj(), "moved").slice(2)).toEqual(before.slice(2));
});

test("a stretched layer dropped into a hidden frame beside its own keeps the width it had on screen", async ({ page }) => {
  const add = (id: string, parent: string, ...sets: string[]) => cli(proj(), ["node", "add", "login", "--parent", parent, "--type", "frame", "--id", id, ...sets.flatMap((entry) => ["--set", entry])]);
  add("tray", "root", 'layout={"mode":"row"}', 'size={"w":"fill","h":50}');
  add("own", "tray", 'layout={"mode":"none"}', 'size={"w":"fill","h":50}');
  add("hid", "tray", 'layout={"mode":"column"}', 'size={"w":150,"h":50}', "visible=false");
  addRect("moved", "own", ['size={"h":14}', 'position={"x":20,"y":10}', ACROSS]);
  const before = renderedBox(proj(), "moved");
  await page.setViewportSize({ width: 1440, height: 1600 });
  const posts = await open(page);
  await boxOf(page, "moved");
  await layersDrop(page, "moved", "hid");
  await answered(posts, 1);
  expect(nodeIn(proj(), "moved")!.size.w).toBe(before[2]);
});

test("a scale layer lifted out of the only frame that gave it height is refused, not written as zero", async ({ page }) => {
  cli(proj(), ["node", "add", "login", "--parent", "root", "--type", "frame", "--id", "hr", "--index", "3", "--set", 'layout={"mode":"row"}', "--set", 'size={"w":"fill","h":"hug"}']);
  addRect("moved", "hr", ['size={"w":120,"h":40}', SCALE_Y]);
  const original = bytesOf(proj());
  await page.setViewportSize({ width: 1440, height: 1500 });
  const posts = await open(page);
  const from = centre(await boxOf(page, "moved"));
  await page.keyboard.down("Control");
  await dragBetween(page, from, { x: from.x + 40, y: from.y + 3 });
  await page.keyboard.up("Control");
  await expect(page.getByTestId("canvas-alert-text")).toContainText('"hr" has no room');
  await settle(page);
  expect(posts).toHaveLength(0);
  expect(bytesOf(proj()).equals(original)).toBe(true);
});

test("a fill layer dropped into auto layout keeps its size, whether or not the layout has room", async ({ page }) => {
  cli(proj(), ["node", "add", "login", "--parent", "root", "--type", "frame", "--id", "full", "--index", "3", "--set", 'layout={"mode":"column"}', "--set", 'size={"w":200,"h":60}']);
  addRect("block", "full", ['size={"w":50,"h":80}']);
  addRect("wide", "canvas-box", ['size={"w":"fill","h":14}', 'position={"x":100,"y":140}']);
  addRect("high", "canvas-box", ['size={"w":20,"h":"fill"}', 'position={"x":330,"y":60}']);
  await page.setViewportSize({ width: 1440, height: 1500 });
  const posts = await open(page);
  await layersDrop(page, "wide", "list");
  await answered(posts, 1);
  expect(posts[0].keys).toEqual(["size.w"]);
  expect(renderedBox(proj(), "wide")[2]).toBe(264);
  await layersDrop(page, "high", "full");
  await answered(posts, 2);
  expect(posts[1].keys).toEqual(["size.h"]);
  expect(renderedBox(proj(), "high").slice(2)).toEqual([20, 100]);
});

test("a Ctrl move of a layer stretched top to bottom out of a frame that hugs it keeps its height", async ({ page }) => {
  addRect("moved", "list", ['size={"w":30,"h":60}', DOWN]);
  const posts = await open(page);
  const box = await boxOf(page, "moved");
  await page.keyboard.down("Control");
  await dragBetween(page, centre(box), { x: centre(box).x + 60, y: centre(box).y - 40 });
  await page.keyboard.up("Control");
  await answered(posts, 1);
  expect(renderedBox(proj(), "moved").slice(2)).toEqual([30, 60]);
});

test("a stretched resize re-planned over a frame an agent shrank stays open", async ({ page }) => {
  const held = await holdSocket(page);
  const posts = await open(page);
  await boxOf(page, "bar");
  const z = await zoomOf(page);
  const start = await handleCentre(page, "e");
  await dragBetween(page, start, { x: start.x - 400 * z, y: start.y }, {
    hold: async () => {
      held.hold();
      cli(proj(), ["node", "set", "login/canvas-box", "size.w=200"]);
    },
  });
  await expect.poll(() => posts.map((post) => post.status)).toEqual([409, 200]);
  held.release();
  expect(nodeIn(proj(), "bar")!.position.x).toBe(99);
  expect(renderedBox(proj(), "bar")[2]).toBe(2);
});

test("a stretched drop re-planned over a frame an agent shrank keeps its width", async ({ page }) => {
  freeFrame("narrow", { w: 120, h: 60 });
  const held = await holdSocket(page);
  const posts = await open(page);
  const narrow = await boxOf(page, "narrow");
  await dragBetween(page, centre(await boxOf(page, "bar")), centre(narrow), {
    hold: async () => {
      held.hold();
      cli(proj(), ["node", "set", "login/narrow", "size.w=40"]);
    },
  });
  await expect.poll(() => posts.map((post) => post.status)).toEqual([409, 200]);
  held.release();
  expect(nodeIn(proj(), "bar")!.position.x).toBe(-82);
  expect(renderedBox(proj(), "bar")[2]).toBe(204);
});

test("a Ctrl move of a scale layer keeps the width an agent set during the drag", async ({ page }) => {
  addRect("moved", "list", ['size={"w":100,"h":20}', SCALE]);
  const held = await holdSocket(page);
  const posts = await open(page);
  const box = await boxOf(page, "moved");
  await page.keyboard.down("Control");
  await dragBetween(page, centre(box), { x: centre(box).x + 40, y: centre(box).y - 30 }, {
    hold: async () => {
      held.hold();
      cli(proj(), ["node", "set", "login/moved", "size.w=200"]);
    },
  });
  await page.keyboard.up("Control");
  await expect.poll(() => posts.map((post) => post.status)).toEqual([409, 200]);
  held.release();
  expect(Math.abs(renderedBox(proj(), "moved")[2] - 200)).toBeLessThanOrEqual(0.1);
});

test("a Layers drop into a hidden frame stays open once the frame is shown", async ({ page }) => {
  cli(proj(), ["node", "add", "login", "--parent", "root", "--type", "frame", "--id", "slim", "--index", "3", "--set", 'layout={"mode":"column"}', "--set", 'size={"w":120,"h":60}']);
  cli(proj(), ["node", "add", "login", "--parent", "slim", "--type", "frame", "--id", "narrow", "--set", 'layout={"mode":"none"}', "--set", 'size={"w":"fill","h":"fill"}', "--set", "visible=false"]);
  await page.setViewportSize({ width: 1440, height: 1500 });
  const posts = await open(page);
  await layersDrop(page, "bar", "narrow");
  await answered(posts, 1);
  expect(nodeIn(proj(), "bar")!.position.x).toBe(-42);
  cli(proj(), ["node", "unset", "login/narrow", "visible"]);
  expect(renderedBox(proj(), "bar")[2]).toBe(204);
});

test("a scale layer dropped into a frame with no width is refused and says why", async ({ page }) => {
  freeFrame("empty", { w: 0, h: 60 });
  cli(proj(), ["node", "set", "login/bar", SCALE, "size.w=50"]);
  await page.setViewportSize({ width: 1440, height: 1500 });
  const posts = await open(page);
  const original = bytesOf(proj());
  await layersDrop(page, "bar", "empty");
  await expect(page.getByTestId("layers-panel").getByTestId("layers-alert-text")).toContainText('"empty" has no room');
  await settle(page);
  expect(posts).toHaveLength(0);
  expect(bytesOf(proj()).equals(original)).toBe(true);
});

test("a click on the canvas that finishes new text opens no second box", async ({ page }) => {
  const posts = await open(page);
  const frame = await boxOf(page, "canvas-box");
  await page.keyboard.press("t");
  await page.mouse.click(at(frame, 0.5, 0.5).x, at(frame, 0.5, 0.5).y);
  await page.keyboard.type("Hi");
  await page.mouse.click(at(frame, 0.8, 0.8).x, at(frame, 0.8, 0.8).y);
  await answered(posts, 1);
  await settle(page);
  await expect(page.getByTestId("inline-text-new")).toHaveCount(0);
  expect(childIds(proj(), "canvas-box")).toContain("text-1");
});

const COLLAPSES: Array<[string, string, number, number]> = [
  ["e", "e", -400, 0],
  ["w", "w", 400, 0],
  ["s", "s", 0, -400],
  ["n", "n", 0, 400],
  ["se", "se", -400, -400],
  ["nw", "nw", 400, 400],
];

for (const [label, dir, dx, dy] of COLLAPSES) {
  test(`a ${label} drag of a node past its opposite edge stops at one pixel`, async ({ page }) => {
    const posts = await open(page);
    await boxOf(page, "dot");
    const z = await zoomOf(page);
    const start = await handleCentre(page, dir);
    await dragBetween(page, start, { x: start.x + dx * z, y: start.y + dy * z });
    await answered(posts, 1);
    const dot = nodeIn(proj(), "dot")!;
    expect(dot.size.w).toBeGreaterThanOrEqual(1);
    expect(dot.size.h).toBeGreaterThanOrEqual(1);
    const rendered = renderedBox(proj(), "dot");
    expect(rendered[2]).toBeGreaterThanOrEqual(1);
    expect(rendered[3]).toBeGreaterThanOrEqual(1);
    if (dir.includes("e") || dir.includes("w")) expect(dot.size.w).toBe(1);
    if (dir.includes("n") || dir.includes("s")) expect(dot.size.h).toBe(1);
    expect(await page.getByTestId("outline-selected").count()).toBe(1);
  });
}

test("a Ctrl free move of a node that fills its width in auto layout keeps its rendered size", async ({ page }) => {
  const posts = await open(page);
  const before = renderedBox(proj(), "b");
  const box = await boxOf(page, "b");
  await page.keyboard.down("Control");
  await dragBetween(page, centre(box), { x: centre(box).x + 40, y: centre(box).y + 30 });
  await page.keyboard.up("Control");
  await answered(posts, 1);
  const b = nodeIn(proj(), "b")!;
  expect(b.position.absolute).toBe(true);
  expect(b.size).toEqual({ w: Math.round(before[2]), h: 40 });
  const after = renderedBox(proj(), "b");
  expect(Math.abs(after[2] - before[2])).toBeLessThanOrEqual(0.5);
  expect(after[3]).toBe(before[3]);
  const screenAfter = await outline(page);
  expect(Math.abs(screenAfter.width - box.width)).toBeLessThanOrEqual(1);
  expect(Math.abs(screenAfter.height - box.height)).toBeLessThanOrEqual(1);
});

test("a Ctrl free move of a stretched layer out of auto layout keeps its rendered size", async ({ page }) => {
  cli(proj(), ["node", "add", "login", "--parent", "list", "--type", "rect", "--id", "flowbar", "--set", 'size={"w":120,"h":30}', "--set", 'constraints={"h":"left-right","v":"top"}', "--set", "fill=#996633"]);
  const posts = await open(page);
  const before = renderedBox(proj(), "flowbar");
  const box = await boxOf(page, "flowbar");
  await page.keyboard.down("Control");
  await dragBetween(page, centre(box), { x: centre(box).x + 40, y: centre(box).y - 30 });
  await page.keyboard.up("Control");
  await answered(posts, 1);
  const flowbar = nodeIn(proj(), "flowbar")!;
  expect(flowbar.position.absolute).toBe(true);
  expect(flowbar.size).toEqual({ w: 120, h: 30 });
  const after = renderedBox(proj(), "flowbar");
  expect(Math.abs(after[2] - before[2])).toBeLessThanOrEqual(1);
  expect(after[3]).toBe(before[3]);
  await expect(page.getByTestId("canvas-alert-text")).toHaveText(STRETCH_X);
});

const FILL_X = "This layer fills the width. Give it a fixed width to move it sideways.";

test("a placed layer that fills the width from one edge is not resized by a sideways move or nudge", async ({ page }) => {
  cli(proj(), ["node", "add", "login", "--parent", "root", "--type", "frame", "--id", "fill-box", "--index", "3", "--set", 'layout={"mode":"none"}', "--set", 'size={"w":"fill","h":60}', "--set", "fill=#E0E0F0"]);
  cli(proj(), ["node", "add", "login", "--parent", "fill-box", "--type", "rect", "--id", "wide", "--set", 'size={"w":"fill","h":20}', "--set", 'position={"x":40,"y":10}', "--set", "fill=#7755AA"]);
  const posts = await open(page);
  const rendered = renderedBox(proj(), "wide");
  const before = await boxOf(page, "wide");
  const z = await zoomOf(page);
  const original = bytesOf(proj());
  await dragBetween(page, centre(before), { x: centre(before).x + 40 * z, y: centre(before).y }, {
    release: false,
    hold: async () => {
      const mid = await outline(page);
      expect(mid.x).toBeCloseTo(before.x, 0);
      expect(mid.width).toBeCloseTo(before.width, 0);
    },
  });
  await page.mouse.up();
  await expect(page.getByTestId("canvas-alert-text")).toHaveText(FILL_X);
  await settle(page);
  expect(posts).toHaveLength(0);
  expect(bytesOf(proj()).equals(original)).toBe(true);

  await dragBetween(page, centre(before), { x: centre(before).x + 40 * z, y: centre(before).y + 15 * z });
  await answered(posts, 1);
  expect(posts[0].keys).toEqual(["position.y"]);
  expect(nodeIn(proj(), "wide")!.position).toEqual({ x: 40, y: 25 });
  expect(nodeIn(proj(), "wide")!.size).toEqual({ w: "fill", h: 20 });
  expect(renderedBox(proj(), "wide")[2]).toBe(rendered[2]);

  await nudgeOn(page, "wide", "ArrowRight");
  await expect(page.getByTestId("canvas-alert-text")).toHaveText(FILL_X);
  await settle(page);
  expect(posts).toHaveLength(1);
  await page.keyboard.press("ArrowDown");
  await answered(posts, 2);
  expect(posts[1].keys).toEqual(["position.y"]);
  expect(nodeIn(proj(), "wide")!.position).toEqual({ x: 40, y: 26 });
  expect(renderedBox(proj(), "wide")[2]).toBe(rendered[2]);
});

test("a nudge writes the position and nothing else", async ({ page }) => {
  const posts = await open(page);
  expect(nodeIn(proj(), "dot")!.position).toEqual({ x: 20, y: 20 });
  await nudgeOn(page, "dot", "ArrowRight");
  await answered(posts, 1);
  expect(posts[0].keys).toEqual(["position.x"]);
  expect(nodeIn(proj(), "dot")!.position).toEqual({ x: 21, y: 20 });
  await page.keyboard.press("Shift+ArrowDown");
  await answered(posts, 2);
  expect(posts[1].keys).toEqual(["position.y"]);
  expect(nodeIn(proj(), "dot")!.position).toEqual({ x: 21, y: 28 });
  expect(nodeIn(proj(), "dot")!.size).toEqual({ w: 40, h: 40 });
});

function draggingRows(page: Page) {
  return page.locator(".layer-row.dragging");
}

async function rowDrag(page: Page, from: string, to: string, options: { release?: boolean; hold?: () => Promise<void> } = {}) {
  const start = await rowCentre(page, from);
  const box = (await page.getByTestId(`layer-${to}`).boundingBox())!;
  await dragBetween(page, start, at(box, 0.5, 0.15), options);
}

test("rows of the Layers panel cannot be text selected", async ({ page }) => {
  await open(page);
  const style = await page.getByTestId("layer-a").evaluate((row) => getComputedStyle(row).userSelect);
  expect(style).toBe("none");
});

test("a Layers drag started over a leftover text selection is still a Layers drag", async ({ page }) => {
  const posts = await open(page);
  await page.evaluate(() => {
    const rows = document.querySelector('[data-testid="layers-panel"] .rows')!;
    const range = document.createRange();
    range.selectNodeContents(rows);
    const selection = getSelection()!;
    selection.removeAllRanges();
    selection.addRange(range);
  });
  await rowDrag(page, "c", "a", {
    release: false,
    hold: async () => {
      await expect(draggingRows(page)).toHaveCount(1);
    },
  });
  await page.mouse.up();
  await expect.poll(() => childIds(proj(), "list")).toEqual(["c", "a", "b"]);
  await expect(draggingRows(page)).toHaveCount(0);
  expect(posts.filter((post) => post.url.startsWith("ops"))).toHaveLength(1);
  expect(await page.evaluate(() => getSelection()!.toString())).toBe("");
});

test("Escape cancels a Layers drag over a text selection and the next drag starts clean", async ({ page }) => {
  const posts = await open(page);
  await page.evaluate(() => {
    const rows = document.querySelector('[data-testid="layers-panel"] .rows')!;
    const range = document.createRange();
    range.selectNodeContents(rows);
    getSelection()!.removeAllRanges();
    getSelection()!.addRange(range);
  });
  const original = bytesOf(proj());
  await rowDrag(page, "a", "c", {
    release: false,
    hold: async () => {
      await expect(draggingRows(page)).toHaveCount(1);
      await page.keyboard.press("Escape");
      await expect(draggingRows(page)).toHaveCount(0);
    },
  });
  await page.mouse.up();
  await settle(page);
  expect(bytesOf(proj()).equals(original)).toBe(true);
  expect(posts).toHaveLength(0);
  await expect(draggingRows(page)).toHaveCount(0);
  await rowDrag(page, "c", "a");
  await expect.poll(() => childIds(proj(), "list")).toEqual(["c", "a", "b"]);
  await expect(draggingRows(page)).toHaveCount(0);
});

test("a Layers drag released outside the window writes nothing and leaves no row marked dragging", async ({ page }) => {
  const posts = await open(page);
  const original = bytesOf(proj());
  const start = await rowCentre(page, "b");
  await page.mouse.move(start.x, start.y);
  await page.mouse.down();
  await page.mouse.move(start.x + 5, start.y - 20, { steps: 4 });
  await expect(draggingRows(page)).toHaveCount(1);
  await page.mouse.move(-40, -40, { steps: 4 });
  await page.mouse.up();
  await settle(page);
  await expect(draggingRows(page)).toHaveCount(0);
  expect(bytesOf(proj()).equals(original)).toBe(true);
  expect(posts).toHaveLength(0);
  await rowDrag(page, "c", "a");
  await expect.poll(() => childIds(proj(), "list")).toEqual(["c", "a", "b"]);
});

test("a Layers drag is abandoned, not written, when the window loses focus", async ({ page }) => {
  const posts = await open(page);
  const original = bytesOf(proj());
  const start = await rowCentre(page, "b");
  await page.mouse.move(start.x, start.y);
  await page.mouse.down();
  await page.mouse.move(start.x + 5, start.y - 20, { steps: 4 });
  await expect(draggingRows(page)).toHaveCount(1);
  await page.evaluate(() => window.dispatchEvent(new Event("blur")));
  await expect(draggingRows(page)).toHaveCount(0);
  await page.mouse.up();
  await settle(page);
  expect(bytesOf(proj()).equals(original)).toBe(true);
  expect(posts).toHaveLength(0);
});

async function leaveRename(page: Page) {
  await page.getByTestId("inspector-tagging").click();
}

test("leaving the rename box with new text keeps the name", async ({ page }) => {
  const posts = await open(page);
  await page.getByTestId("layer-b").dblclick();
  await page.getByTestId("layer-name-input").fill("Heading");
  await leaveRename(page);
  await expect.poll(() => nodeIn(proj(), "b")!.name).toBe("Heading");
  await expect(page.getByTestId("layer-name-input")).toHaveCount(0);
  expect(posts).toHaveLength(1);
  expect(childIds(proj(), "list")).toEqual(["a", "b", "c"]);
});

test("Escape in the rename box, empty text and unchanged text write nothing", async ({ page }) => {
  cli(proj(), ["node", "set", "login/c", "name=Gamma"]);
  const posts = await open(page);
  const original = bytesOf(proj());
  await page.getByTestId("layer-b").dblclick();
  await page.getByTestId("layer-name-input").fill("Typed");
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("layer-name-input")).toHaveCount(0);
  await leaveRename(page);
  await page.getByTestId("layer-c").dblclick();
  await page.getByTestId("layer-name-input").fill("");
  await leaveRename(page);
  await expect(page.getByTestId("layer-name-input")).toHaveCount(0);
  await page.getByTestId("layer-c").dblclick();
  await page.getByTestId("layer-name-input").fill("Gamma");
  await leaveRename(page);
  await expect(page.getByTestId("layer-name-input")).toHaveCount(0);
  await settle(page);
  expect(posts).toHaveLength(0);
  expect(bytesOf(proj()).equals(original)).toBe(true);
  expect(nodeIn(proj(), "b")!.name).toBeUndefined();
  expect(nodeIn(proj(), "c")!.name).toBe("Gamma");
});
