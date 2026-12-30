import { expect, test, type Page } from "@playwright/test";
import { readFileSync } from "node:fs";
import path from "node:path";
import { cleanup, copyFixture, startServer, type RunningServer } from "./support/server";
import { at, boxOf, bytesOf, centre, childIds, cli, designSnapshot, dragBetween, holdSocket, nodeIn, openLogin, parentIdOf, pick, readScreen, sameSnapshot, seedShapes, shot, watchPosts, zoomOf, type Post, type Rect } from "./support/manipulate";

let server: RunningServer | null = null;
let project: string | null = null;

test.beforeEach(async () => {
  project = copyFixture("basic");
  seedShapes(project);
  server = await startServer(project);
});

test.afterEach(() => {
  cleanup(server, project);
  server = null;
  project = null;
});

const url = () => server!.url;
const proj = () => project!;

test("reorder_vs_absolute_vs_reparent", async ({ page }) => {
  await openLogin(page, url());
  const a = await boxOf(page, "a");
  const b = await boxOf(page, "b");
  await dragBetween(page, centre(b), at(a, 0.5, 0.15));
  await expect.poll(() => childIds(proj(), "list")).toEqual(["b", "a", "c"]);
  expect(nodeIn(proj(), "b")!.position).toBeUndefined();

  const dot = await boxOf(page, "dot");
  await dragBetween(page, centre(dot), { x: centre(dot).x + 40, y: centre(dot).y + 20 });
  await expect.poll(() => nodeIn(proj(), "dot")!.position).toBeDefined();
  expect(parentIdOf(proj(), "dot")).toBe("canvas-box");

  const c = await boxOf(page, "c");
  const frame = await boxOf(page, "canvas-box");
  await dragBetween(page, centre(c), at(frame, 0.7, 0.7));
  await expect.poll(() => parentIdOf(proj(), "c")).toBe("canvas-box");
});

test("draw_rect_in_column_appends", async ({ page }) => {
  await openLogin(page, url());
  const list = await boxOf(page, "list");
  await page.keyboard.press("r");
  await expect(page.getByTestId("tool-rect")).toHaveAttribute("aria-pressed", "true");
  await dragBetween(page, at(list, 0.2, 0.2), at(list, 0.5, 0.5));
  await expect.poll(() => childIds(proj(), "list")).toEqual(["a", "b", "c", "rect-1"]);
  const drawn = nodeIn(proj(), "rect-1")!;
  expect(drawn.position).toBeUndefined();
  expect(drawn.size).toEqual({ w: expect.any(Number), h: expect.any(Number) });
});

test("inline_text_edit_commits_on_enter", async ({ page }) => {
  await openLogin(page, url());
  const title = await boxOf(page, "title");
  await page.mouse.dblclick(centre(title).x, centre(title).y);
  const editor = page.getByTestId("inline-text-edit");
  await expect(editor).toBeVisible();
  await page.keyboard.press("Control+a");
  await page.keyboard.type("Hello there");
  await page.keyboard.press("Enter");
  await expect.poll(() => nodeIn(proj(), "title")!.text).toBe("Hello there");
  await expect(editor).toHaveCount(0);
});

const PARAGRAPH = "This paragraph is long enough to need three lines in the mockup, so the person who edits it must see all of it at once and not one line.";

async function editBoxOf(page: Page, id: string): Promise<{ drawn: Rect; edited: Rect }> {
  const drawn = await boxOf(page, id);
  await page.mouse.dblclick(centre(drawn).x, centre(drawn).y);
  const edited = await page.getByTestId("inline-text-edit").boundingBox();
  if (!edited) throw new Error(`no text box for ${id}`);
  return { drawn, edited };
}

function expectSameBox(edited: Rect, drawn: Rect): void {
  for (const side of ["x", "y", "width", "height"] as const) expect(Math.abs(edited[side] - drawn[side]), side).toBeLessThanOrEqual(3);
}

test("a paragraph is edited in its own box, with the lines it is drawn with", async ({ page }) => {
  cli(proj(), ["node", "add", "login", "--parent", "root", "--type", "text", "--id", "para", "--index", "1", "--set", `text=${PARAGRAPH}`]);
  cli(proj(), ["node", "add", "login", "--parent", "root", "--type", "text", "--id", "lines", "--index", "2", "--set", "text=First line\nSecond line", "--set", "align=center"]);
  await openLogin(page, url());
  const para = await editBoxOf(page, "para");
  expectSameBox(para.edited, para.drawn);
  await shot(page, "m9-fix-paragraph.png");
  await page.keyboard.press("Escape");
  const lines = await editBoxOf(page, "lines");
  expectSameBox(lines.edited, lines.drawn);
  await expect(page.getByTestId("inline-text-edit")).toHaveCSS("text-align", "center");
  await page.keyboard.press("End");
  await page.keyboard.type("!");
  await page.keyboard.press("Enter");
  await expect.poll(() => nodeIn(proj(), "lines")!.text).toBe("First line\nSecond line!");
});

test("a stretched text and a heading are edited in their own type size", async ({ page }) => {
  cli(proj(), ["node", "add", "login", "--parent", "canvas-box", "--type", "text", "--id", "high", "--set", "text=Short", "--set", 'size={"w":120,"h":140}', "--set", 'position={"x":80,"y":5}']);
  await openLogin(page, url());
  const zoom = await zoomOf(page);
  const sizeIn = async (id: string) => {
    const boxes = await editBoxOf(page, id);
    expectSameBox(boxes.edited, boxes.drawn);
    const size = await page.getByTestId("inline-text-edit").evaluate((element) => Number.parseFloat(getComputedStyle(element).fontSize));
    await page.keyboard.press("Escape");
    return size / zoom;
  };
  expect(await sizeIn("high")).toBeCloseTo(16, 0);
  expect(await sizeIn("title")).toBeCloseTo(24, 0);
});

test("a one-line text grows while it is typed and wraps at the edge of its parent", async ({ page }) => {
  cli(proj(), ["node", "add", "login", "--parent", "canvas-box", "--type", "text", "--id", "tag", "--set", "text=Tag", "--set", 'position={"x":200,"y":60}']);
  await openLogin(page, url());
  const parent = await boxOf(page, "canvas-box");
  const { drawn, edited } = await editBoxOf(page, "tag");
  expectSameBox(edited, drawn);
  await page.keyboard.type("A longer tag");
  const longer = (await page.getByTestId("inline-text-edit").boundingBox())!;
  expect(longer.width).toBeGreaterThan(drawn.width * 2);
  expect(Math.abs(longer.height - drawn.height)).toBeLessThanOrEqual(3);
  await page.keyboard.type(" that goes on and on until it has to wrap");
  const wrapped = (await page.getByTestId("inline-text-edit").boundingBox())!;
  expect(wrapped.x + wrapped.width).toBeLessThanOrEqual(parent.x + parent.width + 3);
  expect(wrapped.height).toBeGreaterThan(drawn.height * 1.8);
});

test("instance_child_text_edits_prop", async ({ page }) => {
  await openLogin(page, url());
  const label = await boxOf(page, "email.label");
  await page.mouse.dblclick(centre(label).x, centre(label).y);
  await expect(page.getByTestId("inline-text-edit")).toBeVisible();
  await page.keyboard.press("Control+a");
  await page.keyboard.type("Work email");
  await page.keyboard.press("Enter");
  await expect.poll(() => nodeIn(proj(), "email")!.props?.label).toBe("Work email");
});

test("resize_writes_numbers", async ({ page }) => {
  await openLogin(page, url());
  const dot = await boxOf(page, "dot");
  const z = await zoomOf(page);
  const handle = await page.getByTestId("handle-se").boundingBox();
  const from = { x: handle!.x + handle!.width / 2, y: handle!.y + handle!.height / 2 };
  expect(dot.width).toBeGreaterThan(0);
  await dragBetween(page, from, { x: from.x + 30 * z, y: from.y + 20 * z });
  await expect.poll(() => nodeIn(proj(), "dot")!.size).toEqual({ w: 70, h: 60 });
});

test("layers eye hides and shows", async ({ page }) => {
  await openLogin(page, url());
  await page.getByTestId("layer-eye-a").click();
  await expect.poll(() => nodeIn(proj(), "a")!.visible).toBe(false);
  await expect(page.getByTestId("layer-a")).toBeVisible();
  await page.getByTestId("layer-eye-a").click();
  await expect.poll(() => nodeIn(proj(), "a")!.visible).toBeUndefined();
});

test("layers rename and id change follow references", async ({ page }) => {
  await openLogin(page, url());
  await page.getByTestId("layer-title").dblclick();
  await page.getByTestId("layer-name-input").fill("Heading");
  await page.keyboard.press("Enter");
  await expect.poll(() => nodeIn(proj(), "title")!.name).toBe("Heading");
  await page.getByTestId("layer-submit").dblclick({ modifiers: ["Alt"] });
  await page.getByTestId("layer-id-input").fill("go");
  await page.keyboard.press("Enter");
  await expect.poll(() => nodeIn(proj(), "go")).not.toBeNull();
  const flows = readFileSync(path.join(proj(), "design", "flows.json"), "utf8");
  expect(flows).toContain("login/go");
  expect(flows).not.toContain("login/submit");
});

test("delete of a referenced node asks, then removes anyway", async ({ page }) => {
  await openLogin(page, url());
  await pick(page, "submit");
  await page.getByTestId("layer-submit").focus();
  await page.keyboard.press("Delete");
  await expect(page.getByTestId("layers-alert")).toBeVisible();
  await expect(nodeIn(proj(), "submit")).not.toBeNull();
  await page.getByTestId("layers-alert-remove-anyway").click();
  await expect.poll(() => nodeIn(proj(), "submit")).toBeNull();
});

test("Ctrl+D twice makes copy and copy-2", async ({ page }) => {
  await openLogin(page, url());
  await page.getByTestId("layer-a").click();
  await page.keyboard.press("Control+d");
  await expect.poll(() => childIds(proj(), "list")).toContain("a-copy");
  await page.keyboard.press("Control+d");
  await expect.poll(() => childIds(proj(), "list")).toContain("a-copy-2");
});

test("a duplicate in a free frame lies beside its original, and one undo takes it away", async ({ page }) => {
  await openLogin(page, url());
  const before = bytesOf(proj());
  const dot = await boxOf(page, "dot");
  const zoom = await zoomOf(page);
  await page.keyboard.press("Control+d");
  await expect.poll(() => nodeIn(proj(), "dot-copy")?.position).toEqual({ x: 28, y: 28 });
  await expect(page.getByTestId("inspector-id")).toHaveText("dot-copy");
  const copy = await boxOf(page, "dot-copy");
  expect(copy.x - dot.x).toBeCloseTo(8 * zoom, 0);
  await page.keyboard.press("Control+z");
  await expect.poll(() => bytesOf(proj()).equals(before)).toBe(true);
});

test("Shift and an arrow move a layer by 8", async ({ page }) => {
  await openLogin(page, url());
  const dot = await boxOf(page, "dot");
  await page.mouse.click(centre(dot).x, centre(dot).y);
  await page.keyboard.press("Shift+ArrowRight");
  await expect.poll(() => nodeIn(proj(), "dot")!.position).toEqual({ x: 28, y: 20 });
});

test("undo and redo of an id change keep the layer selected", async ({ page }) => {
  await openLogin(page, url());
  await page.getByTestId("layer-title").dblclick({ modifiers: ["Alt"] });
  await page.getByTestId("layer-id-input").fill("heading");
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("inspector-id")).toHaveText("heading");
  await page.keyboard.press("Control+z");
  await expect(page.getByTestId("inspector-id")).toHaveText("title");
  await page.keyboard.press("Control+Shift+z");
  await expect(page.getByTestId("inspector-id")).toHaveText("heading");
});

test("undo of an added layer does not select its neighbour", async ({ page }) => {
  await openLogin(page, url());
  const frame = await boxOf(page, "canvas-box");
  await page.keyboard.press("r");
  await dragBetween(page, at(frame, 0.5, 0.3), at(frame, 0.7, 0.6));
  await expect(page.getByTestId("inspector-id")).toHaveText("rect-1");
  await page.keyboard.press("Control+z");
  await expect(page.getByTestId("layer-rect-1")).toHaveCount(0);
  await expect(page.getByTestId("inspector-id")).toHaveCount(0);
});

test("Escape closes the insert menu opened with the mouse, and the keys work again", async ({ page }) => {
  await openLogin(page, url());
  await page.getByTestId("insert-button").click();
  await expect(page.getByTestId("insert-menu")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("insert-menu")).toHaveCount(0);
  await expect(page.getByTestId("insert-button")).toBeFocused();
  await page.keyboard.press("r");
  await expect(page.getByTestId("tool-rect")).toHaveAttribute("aria-pressed", "true");
});

test("Escape in the problems list closes the list and keeps the tool", async ({ page }) => {
  await openLogin(page, url());
  await page.keyboard.press("r");
  await page.getByTestId("problems-toggle").click();
  await expect(page.getByTestId("problems-list")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("problems-list")).toHaveCount(0);
  await expect(page.getByTestId("tool-rect")).toHaveAttribute("aria-pressed", "true");
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("tool-rect")).toHaveAttribute("aria-pressed", "false");
});

test("a drop into an instance is refused with the sentence", async ({ page }) => {
  await openLogin(page, url());
  const email = await boxOf(page, "email");
  const a = await boxOf(page, "a");
  const before = bytesOf(proj());
  await dragBetween(page, centre(a), centre(email));
  await shot(page, "task-6-refused.png");
  expect(bytesOf(proj()).equals(before)).toBe(true);
  await expect(page.getByTestId("canvas-alert")).toContainText("edit the component, or detach the instance");
  await expect(page.getByTestId("canvas-alert-open-component")).toBeVisible();
});

test("an unbound instance child shows the sentence and Open component", async ({ page }) => {
  await openLogin(page, url());
  await page.getByTestId("layer-email.input").click();
  await expect(page.getByTestId("inspector-instance-note")).toContainText("edit the component, or detach the instance");
  await page.getByTestId("inspector-open-component").click();
  await expect.poll(() => page.evaluate(() => location.hash)).toContain("#/component/text-field");
});

test("insert menu adds a snippet, an icon and an image placeholder", async ({ page }) => {
  await openLogin(page, url());
  await pick(page, "list");
  await page.getByTestId("insert-button").click();
  await expect(page.getByTestId("insert-menu")).toBeVisible();
  await shot(page, "task-6-insert.png");
  await page.getByTestId("insert-image").click();
  await expect.poll(() => childIds(proj(), "list")).toContain("image-1");
  expect(nodeIn(proj(), "image-1")!.src).toBe("placeholder:image-1");
  await page.getByTestId("insert-button").click();
  const snippet = page.locator('[data-testid^="insert-snippet-"]').first();
  await snippet.click();
  await expect.poll(() => childIds(proj(), "list").length).toBeGreaterThan(4);
});

test("a nudge and a delete act on a node selected on the canvas", async ({ page }) => {
  await openLogin(page, url());
  const dot = await boxOf(page, "dot");
  await page.mouse.click(centre(dot).x, centre(dot).y);
  await page.keyboard.press("ArrowRight");
  await expect.poll(() => nodeIn(proj(), "dot")!.position.x).toBe(21);
  await page.keyboard.press("Shift+ArrowDown");
  await expect.poll(() => nodeIn(proj(), "dot")!.position.y).toBe(28);
  await page.keyboard.press("Delete");
  await expect.poll(() => nodeIn(proj(), "dot")).toBeNull();
  expect(readScreen(proj()).root.id).toBe("root");
});

test("a drag shows the insertion line and a free move shows guides", async ({ page }) => {
  await openLogin(page, url());
  const a = await boxOf(page, "a");
  const c = await boxOf(page, "c");
  await dragBetween(page, centre(a), at(c, 0.5, 0.85), {
    release: false,
    hold: async () => {
      await expect(page.getByTestId("insertion-line")).toHaveCount(1);
      await shot(page, "task-6-drag.png");
    },
  });
  await page.keyboard.press("Escape");
  await page.mouse.up();
  const dot = await boxOf(page, "dot");
  await dragBetween(page, centre(dot), { x: centre(dot).x + 12, y: centre(dot).y }, {
    release: false,
    hold: async () => {
      await shot(page, "task-6-free-move.png");
    },
  });
  await page.mouse.up();
});
let watched: Post[] = [];

async function openHeld(page: Page) {
  const held = await holdSocket(page);
  watched = watchPosts(page);
  await openLogin(page, url());
  return held;
}

test("a south resize keeps the width an agent set during the drag", async ({ page }) => {
  const held = await openHeld(page);
  await boxOf(page, "dot");
  const z = await zoomOf(page);
  const handle = centre((await page.getByTestId("handle-s").boundingBox())!);
  await dragBetween(page, handle, { x: handle.x, y: handle.y + 25 * z }, {
    release: false,
    hold: async () => {
      held.hold();
      cli(proj(), ["node", "set", "login/dot", "size.w=100"]);
    },
  });
  await page.mouse.up();
  await expect.poll(() => watched.map((post) => post.status)).toEqual([409, 200]);
  expect(nodeIn(proj(), "dot")!.size).toEqual({ w: 100, h: 65 });
  expect(watched[1].keys).toEqual(["size.h"]);
  held.release();
});

test("a south resize of a node that fills its width leaves the width alone", async ({ page }) => {
  const posts = watchPosts(page);
  await openLogin(page, url());
  await boxOf(page, "a");
  const z = await zoomOf(page);
  const handle = centre((await page.getByTestId("handle-s").boundingBox())!);
  await dragBetween(page, handle, { x: handle.x, y: handle.y + 25 * z });
  await expect.poll(() => posts.map((post) => post.status)).toEqual([200]);
  expect(posts[0].keys).toEqual(["size.h"]);
  expect(nodeIn(proj(), "a")!.size).toEqual({ w: "fill", h: 65 });
});

test("a horizontal move keeps the y an agent set during the drag", async ({ page }) => {
  const held = await openHeld(page);
  const dot = await boxOf(page, "dot");
  const z = await zoomOf(page);
  await dragBetween(page, centre(dot), { x: centre(dot).x + 50 * z, y: centre(dot).y }, {
    release: false,
    hold: async () => {
      held.hold();
      cli(proj(), ["node", "set", "login/dot", "position.y=90"]);
    },
  });
  await page.mouse.up();
  await expect.poll(() => watched.map((post) => post.status)).toEqual([409, 200]);
  expect(nodeIn(proj(), "dot")!.position).toEqual({ x: 70, y: 90 });
  expect(watched[1].keys).toEqual(["position.x"]);
  held.release();
});

test("a right-constrained node dragged 50 canvas px moves 50 px and the file holds the right inset", async ({ page }) => {
  const posts = watchPosts(page);
  await openLogin(page, url());
  const before = await boxOf(page, "pin");
  const z = await zoomOf(page);
  await dragBetween(page, centre(before), { x: centre(before).x - 50 * z, y: centre(before).y });
  await expect.poll(() => posts.map((post) => post.status)).toEqual([200]);
  expect(posts[0].keys).toEqual(["position.x"]);
  const pin = nodeIn(proj(), "pin")!;
  expect(pin.position).toEqual({ x: 70, y: 100 });
  expect(pin.constraints).toEqual({ h: "right", v: "top" });
  const after = await boxOf(page, "pin");
  expect(Math.abs(before.x - after.x - 50 * z)).toBeLessThanOrEqual(0.5);
  expect(Math.abs(before.y - after.y)).toBeLessThanOrEqual(0.5);
});

test("snap guides show and the node lands on the edge", async ({ page }) => {
  await openLogin(page, url());
  const frame = await boxOf(page, "canvas-box");
  const dot = await boxOf(page, "dot");
  const zoom = dot.width / 40;
  const shift = dot.x - frame.x - 1.5;
  await dragBetween(page, centre(dot), { x: centre(dot).x - shift, y: centre(dot).y }, {
    release: false,
    hold: async () => {
      await expect.poll(() => page.getByTestId("snap-guide").count()).toBeGreaterThan(0);
      await shot(page, "task-6-free-move.png");
    },
  });
  await page.mouse.up();
  await expect.poll(() => nodeIn(proj(), "dot")!.position.x).toBe(0);
  expect(zoom).toBeGreaterThan(0);
});

test("Escape during a resize writes nothing", async ({ page }) => {
  await openLogin(page, url());
  await boxOf(page, "dot");
  const original = bytesOf(proj());
  const handle = centre((await page.getByTestId("handle-se").boundingBox())!);
  await dragBetween(page, handle, { x: handle.x + 40, y: handle.y + 40 }, { release: false });
  await page.keyboard.press("Escape");
  await page.mouse.up();
  await page.waitForTimeout(600);
  expect(bytesOf(proj()).equals(original)).toBe(true);
});

for (const gesture of ["move", "resize", "draw"] as const) {
  test(`a ${gesture} is given up when the window loses the focus`, async ({ page }) => {
    await openLogin(page, url());
    const dot = await boxOf(page, "dot");
    const frame = await boxOf(page, "canvas-box");
    const original = bytesOf(proj());
    if (gesture === "draw") {
      await page.keyboard.press("r");
      await dragBetween(page, at(frame, 0.5, 0.3), at(frame, 0.7, 0.6), { release: false });
    } else {
      if (gesture === "resize") await pick(page, "dot");
      const from = gesture === "move" ? centre(dot) : centre((await page.getByTestId("handle-se").boundingBox())!);
      await dragBetween(page, from, { x: from.x + 40, y: from.y + 30 }, { release: false });
      await expect.poll(async () => (await page.getByTestId("outline-selected").boundingBox())?.x !== dot.x || gesture === "resize").toBe(true);
    }
    await page.evaluate(() => window.dispatchEvent(new Event("blur")));
    await page.mouse.move(at(frame, 0.8, 0.8).x, at(frame, 0.8, 0.8).y);
    await page.mouse.up();
    await page.waitForTimeout(600);
    expect(bytesOf(proj()).equals(original)).toBe(true);
    if (gesture !== "draw") expect(Math.abs((await boxOf(page, "dot")).x - dot.x)).toBeLessThan(1);
  });
}

test("a rename typed with the keyboard only changes the name", async ({ page }) => {
  await openLogin(page, url());
  await page.getByTestId("layer-b").dblclick();
  await expect(page.getByTestId("layer-name-input")).toBeFocused();
  await page.keyboard.press("Backspace");
  await page.keyboard.type("Hello");
  await page.keyboard.press("Enter");
  await expect.poll(() => nodeIn(proj(), "b")!.name).toBe("Hello");
  expect(childIds(proj(), "list")).toEqual(["a", "b", "c"]);
  await expect(page.getByTestId("tool-select")).toHaveAttribute("aria-pressed", "true");
});

test("an instance is moved by pressing on its content", async ({ page }) => {
  await openLogin(page, url());
  const list = await boxOf(page, "list");
  const label = await boxOf(page, "submit.label");
  await dragBetween(page, centre(label), at(list, 0.5, 0.1));
  await expect.poll(() => parentIdOf(proj(), "submit")).toBe("list");
  await expect(page.getByTestId("canvas-alert")).toHaveCount(0);
});

test("a drawn node created after a re-plan is the one that is selected", async ({ page }) => {
  const held = await openHeld(page);
  const list = await boxOf(page, "list");
  await page.keyboard.press("f");
  await dragBetween(page, at(list, 0.2, 0.2), at(list, 0.5, 0.5), {
    release: false,
    hold: async () => {
      held.hold();
      cli(proj(), ["node", "add", "login", "--parent", "list", "--type", "frame", "--id", "frame-1"]);
    },
  });
  await page.mouse.up();
  await expect.poll(() => childIds(proj(), "list")).toContain("frame-2");
  await expect.poll(() => watched.map((post) => post.status)).toEqual([409, 200]);
  expect(childIds(proj(), "list")).toContain("frame-1");
  await expect.poll(() => page.evaluate(() => location.hash)).toContain("node=frame-2");
  held.release();
});

test("an agent insert between pointer down and up does not shift a reorder to the wrong place", async ({ page }) => {
  const held = await openHeld(page);
  const b = await boxOf(page, "b");
  const c = await boxOf(page, "c");
  await dragBetween(page, centre(c), at(b, 0.5, 0.2), {
    release: false,
    hold: async () => {
      held.hold();
      cli(proj(), ["node", "add", "login", "--parent", "list", "--type", "rect", "--id", "x", "--index", "1", "--set", 'size={"w":"fill","h":20}']);
    },
  });
  await page.mouse.up();
  await expect.poll(() => childIds(proj(), "list")).toEqual(["a", "x", "c", "b"]);
  await expect.poll(() => watched.map((post) => post.status)).toEqual([409, 200]);
  held.release();
});

type Gesture = (page: Page) => Promise<void>;

const GESTURES: Record<string, Gesture> = {
  reorder: async (page) => {
    const a = await boxOf(page, "a");
    const b = await boxOf(page, "b");
    await dragBetween(page, centre(b), at(a, 0.5, 0.15));
  },
  "free move": async (page) => {
    const dot = await boxOf(page, "dot");
    await dragBetween(page, centre(dot), { x: centre(dot).x + 30, y: centre(dot).y + 10 });
  },
  "re-parent": async (page) => {
    const c = await boxOf(page, "c");
    const frame = await boxOf(page, "canvas-box");
    await dragBetween(page, centre(c), at(frame, 0.7, 0.4));
  },
  resize: async (page) => {
    await boxOf(page, "dot");
    const handle = centre((await page.getByTestId("handle-se").boundingBox())!);
    await dragBetween(page, handle, { x: handle.x + 20, y: handle.y + 20 });
  },
  draw: async (page) => {
    const list = await boxOf(page, "list");
    await page.keyboard.press("r");
    await dragBetween(page, at(list, 0.2, 0.2), at(list, 0.5, 0.5));
  },
  "add text": async (page) => {
    const frame = await boxOf(page, "canvas-box");
    await page.keyboard.press("t");
    await page.mouse.click(at(frame, 0.5, 0.5).x, at(frame, 0.5, 0.5).y);
    await page.keyboard.type("Hi");
    await page.keyboard.press("Enter");
  },
  "edit text": async (page) => {
    const title = await boxOf(page, "title");
    await page.mouse.dblclick(centre(title).x, centre(title).y);
    await page.keyboard.press("Control+a");
    await page.keyboard.type("Changed");
    await page.keyboard.press("Enter");
  },
  "bound label": async (page) => {
    const label = await boxOf(page, "email.label");
    await page.mouse.dblclick(centre(label).x, centre(label).y);
    await page.keyboard.press("Control+a");
    await page.keyboard.type("Work email");
    await page.keyboard.press("Enter");
  },
  "place instance": async (page) => {
    const frame = await boxOf(page, "canvas-box");
    await page.keyboard.press("i");
    await page.getByTestId("component-option-button").click();
    await page.mouse.click(at(frame, 0.5, 0.5).x, at(frame, 0.5, 0.5).y);
  },
  snippet: async (page) => {
    await pick(page, "list");
    await page.getByTestId("insert-button").click();
    await page.locator('[data-testid^="insert-snippet-"]').first().click();
  },
  icon: async (page) => {
    await pick(page, "list");
    await page.getByTestId("insert-button").click();
    await page.getByTestId("insert-icon").click();
    await page.getByTestId("icon-option").first().click();
  },
  image: async (page) => {
    await pick(page, "list");
    await page.getByTestId("insert-button").click();
    await page.getByTestId("insert-image").click();
  },
  nudge: async (page) => {
    const dot = await boxOf(page, "dot");
    await page.mouse.click(centre(dot).x, centre(dot).y);
    await page.keyboard.press("ArrowRight");
  },
  hide: async (page) => {
    await page.getByTestId("layer-eye-a").click();
  },
  rename: async (page) => {
    await page.getByTestId("layer-title").dblclick();
    await page.keyboard.type("Heading");
    await page.keyboard.press("Enter");
  },
  "change id": async (page) => {
    await page.getByTestId("layer-b").dblclick({ modifiers: ["Alt"] });
    await page.keyboard.type("bee");
    await page.keyboard.press("Enter");
  },
  duplicate: async (page) => {
    await page.getByTestId("layer-a").click();
    await page.keyboard.press("Control+d");
  },
  delete: async (page) => {
    await page.getByTestId("layer-c").click();
    await page.keyboard.press("Delete");
  },
  "remove anyway": async (page) => {
    await pick(page, "submit");
    await page.getByTestId("layer-submit").focus();
    await page.keyboard.press("Delete");
    await page.getByTestId("layers-alert-remove-anyway").click();
  },
};

for (const [name, gesture] of Object.entries(GESTURES)) {
  test(`one undo restores ${name}`, async ({ page }) => {
    await openLogin(page, url());
    const before = designSnapshot(proj());
    await gesture(page);
    await expect.poll(() => sameSnapshot(before, designSnapshot(proj()))).toBe(false);
    await page.waitForTimeout(400);
    await page.keyboard.press("Control+z");
    await expect.poll(() => sameSnapshot(before, designSnapshot(proj()))).toBe(true);
  });
}

test("a keyboard-only path selects, duplicates, switches tools, cancels and deletes", async ({ page }) => {
  await openLogin(page, url());
  const onTree = () => page.evaluate(() => document.activeElement?.getAttribute("aria-label") === "Layers");
  for (let step = 0; step < 60 && !(await onTree()); step += 1) await page.keyboard.press("Tab");
  expect(await onTree()).toBe(true);
  const selected = (id: string) => page.getByTestId(`layer-${id}`).getAttribute("aria-selected");
  for (let step = 0; step < 20 && (await selected("a")) !== "true"; step += 1) await page.keyboard.press("ArrowDown");
  expect(await selected("a")).toBe("true");
  await page.keyboard.press("Control+d");
  await expect.poll(() => childIds(proj(), "list")).toContain("a-copy");
  await page.keyboard.press("r");
  await expect(page.getByTestId("tool-rect")).toHaveAttribute("aria-pressed", "true");
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("tool-select")).toHaveAttribute("aria-pressed", "true");
  for (let step = 0; step < 20 && (await selected("b")) !== "true"; step += 1) await page.keyboard.press("ArrowDown");
  expect(await selected("b")).toBe("true");
  await page.keyboard.press("Delete");
  await expect.poll(() => childIds(proj(), "list")).not.toContain("b");
});

test("the insert menu places an icon", async ({ page }) => {
  await openLogin(page, url());
  await pick(page, "list");
  await page.getByTestId("insert-button").click();
  await page.getByTestId("insert-icon").click();
  await page.getByTestId("icon-option").first().click();
  await expect.poll(() => childIds(proj(), "list")).toContain("icon-1");
  expect(nodeIn(proj(), "icon-1")!.type).toBe("icon");
});
