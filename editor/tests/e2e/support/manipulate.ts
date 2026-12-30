import { expect, type Page } from "@playwright/test";
import { readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import { runCli } from "./server";

export interface RawNode {
  id: string;
  [key: string]: any;
  children?: RawNode[];
}

export function screenFile(project: string, screen = "login"): string {
  return path.join(project, "design", "screens", `${screen}.json`);
}

export function readScreen(project: string, screen = "login"): { root: RawNode; [key: string]: any } {
  return JSON.parse(readFileSync(screenFile(project, screen), "utf8"));
}

export function nodeIn(project: string, id: string, screen = "login"): RawNode | null {
  const find = (node: RawNode): RawNode | null => {
    if (node.id === id) return node;
    for (const child of node.children ?? []) {
      const found = find(child);
      if (found) return found;
    }
    return null;
  };
  return find(readScreen(project, screen).root);
}

export function childIds(project: string, parent: string): string[] {
  return (nodeIn(project, parent)?.children ?? []).map((child) => child.id);
}

export function parentIdOf(project: string, id: string): string | null {
  const find = (node: RawNode): string | null => {
    for (const child of node.children ?? []) {
      if (child.id === id) return node.id;
      const found = find(child);
      if (found) return found;
    }
    return null;
  };
  return find(readScreen(project).root);
}

export function bytesOf(project: string): Buffer {
  return readFileSync(screenFile(project));
}

function must(project: string, args: string[]): void {
  const result = runCli(project, args);
  expect(result.status, `${args.join(" ")}: ${result.stderr || result.stdout}`).toBe(0);
}

export function seedShapes(project: string): void {
  must(project, ["node", "add", "login", "--parent", "root", "--type", "frame", "--id", "list", "--index", "1", "--set", 'layout={"mode":"column","gap":8,"padding":[8,8,8,8]}', "--set", 'size={"w":"fill","h":"hug"}', "--set", "fill=#EEEEEE"]);
  for (const [id, color] of [["a", "#F28B82"], ["b", "#FDD663"], ["c", "#81C995"]]) {
    must(project, ["node", "add", "login", "--parent", "list", "--type", "rect", "--id", id, "--set", 'size={"w":"fill","h":40}', "--set", `fill=${color}`]);
  }
  must(project, ["node", "add", "login", "--parent", "root", "--type", "frame", "--id", "canvas-box", "--index", "2", "--set", 'layout={"mode":"none"}', "--set", 'size={"w":"fill","h":160}', "--set", "fill=#F5F5F5"]);
  must(project, ["node", "add", "login", "--parent", "canvas-box", "--type", "rect", "--id", "pin", "--set", 'size={"w":30,"h":30}', "--set", 'position={"x":20,"y":100}', "--set", 'constraints={"h":"right","v":"top"}', "--set", "fill=#AA66CC"]);
  must(project, ["node", "add", "login", "--parent", "canvas-box", "--type", "rect", "--id", "dot", "--set", 'size={"w":40,"h":40}', "--set", 'position={"x":20,"y":20}', "--set", "fill=#4C8DFF"]);
}

export function seedStretched(project: string): void {
  const put = (id: string, set: string[]) => must(project, ["node", "add", "login", "--parent", "canvas-box", "--type", "rect", "--id", id, ...set.flatMap((entry) => ["--set", entry])]);
  put("bar", ['size={"h":24}', 'position={"x":80,"y":20}', 'constraints={"h":"left-right","v":"top"}', "fill=#33AA77"]);
  put("tall", ['size={"w":30}', 'position={"x":70,"y":60}', 'constraints={"h":"left","v":"top-bottom"}', "fill=#CC5533"]);
  put("limited", ['size={"w":40,"h":40,"minW":30,"maxW":60,"minH":35}', 'position={"x":120,"y":90}', "fill=#3355CC"]);
  must(project, ["node", "add", "login", "--parent", "canvas-box", "--type", "text", "--id", "words", "--set", "text=Hello", "--set", 'position={"x":200,"y":80}']);
}

export function cli(project: string, args: string[]): void {
  must(project, args);
}

export async function openLogin(page: Page, url: string): Promise<void> {
  await page.goto(`${url}#/screen/login`);
  await expect(page.getByTestId("canvas-image")).toBeVisible();
  await expect(page.getByTestId("layer-root")).toBeVisible();
}

export async function withoutFrame(page: Page): Promise<void> {
  const toggle = page.getByTestId("frame-toggle");
  if ((await toggle.getAttribute("aria-pressed")) !== "true") return;
  const width = () => page.getByTestId("canvas-image").evaluate((canvas) => (canvas as HTMLCanvasElement).width);
  const framed = await width();
  await toggle.click();
  await expect(toggle).toHaveAttribute("aria-pressed", "false");
  await expect.poll(width).toBeLessThan(framed);
}

export async function pick(page: Page, id: string): Promise<void> {
  await page.getByTestId(`layer-${id}`).click();
  await expect(page.getByTestId("outline-selected")).toBeVisible();
  await expect.poll(async () => (await page.getByTestId("outline-selected").boundingBox())?.width ?? 0).toBeGreaterThan(0);
}

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export async function boxOf(page: Page, id: string): Promise<Rect> {
  await pick(page, id);
  const box = await page.getByTestId("outline-selected").boundingBox();
  if (!box) throw new Error(`no outline for ${id}`);
  return box;
}

export function centre(box: Rect): { x: number; y: number } {
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
}

export function at(box: Rect, fx: number, fy: number): { x: number; y: number } {
  return { x: box.x + box.width * fx, y: box.y + box.height * fy };
}

export async function dragBetween(page: Page, from: { x: number; y: number }, to: { x: number; y: number }, options: { hold?: () => Promise<void>; steps?: number; release?: boolean } = {}): Promise<void> {
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move((from.x + to.x) / 2, (from.y + to.y) / 2, { steps: 4 });
  await page.mouse.move(to.x, to.y, { steps: options.steps ?? 6 });
  if (options.hold) await options.hold();
  if (options.release !== false) await page.mouse.up();
}

export async function shot(page: Page, name: string): Promise<void> {
  const dir = process.env.PROTODACTYL_SHOT_DIR;
  if (!dir) return;
  await page.screenshot({ path: path.join(dir, name) });
}

export async function viewport(page: Page): Promise<Rect> {
  const box = await page.getByTestId("canvas-viewport").boundingBox();
  if (!box) throw new Error("no viewport");
  return box;
}

export interface Held {
  hold: () => void;
  release: () => void;
}

export async function holdSocket(page: Page): Promise<Held> {
  let held = false;
  const buffered: Array<string | Buffer> = [];
  let client: { send: (message: string | Buffer) => void } | null = null;
  await page.routeWebSocket(/\/ws/, (route) => {
    const upstream = route.connectToServer();
    client = route;
    upstream.onMessage((message) => {
      if (held) buffered.push(message);
      else route.send(message);
    });
    route.onMessage((message) => upstream.send(message));
  });
  return {
    hold: () => {
      held = true;
    },
    release: () => {
      held = false;
      for (const message of buffered.splice(0)) client?.send(message);
    },
  };
}

export interface Post {
  url: string;
  status: number | null;
  keys: string[];
}

export function watchPosts(page: Page): Post[] {
  const posts: Post[] = [];
  const byRequest = new Map<unknown, Post>();
  page.on("request", (request) => {
    if (request.method() !== "POST" || !/\/api\/(ops|undo|redo)/.test(request.url())) return;
    let keys: string[] = [];
    try {
      const body = JSON.parse(request.postData() ?? "null");
      keys = (body?.ops ?? []).flatMap((op: { set?: Record<string, unknown> }) => Object.keys(op.set ?? {}));
    } catch {
      keys = [];
    }
    const entry: Post = { url: request.url().replace(/^.*\/api\//, ""), status: null, keys };
    byRequest.set(request, entry);
    posts.push(entry);
  });
  page.on("response", (response) => {
    const entry = byRequest.get(response.request());
    if (entry) entry.status = response.status();
  });
  return posts;
}

export async function zoomOf(page: Page): Promise<number> {
  return Number(await page.getByTestId("canvas-stage").getAttribute("data-zoom"));
}

export async function handleCentre(page: Page, dir: string): Promise<{ x: number; y: number }> {
  const box = await page.getByTestId(`handle-${dir}`).boundingBox();
  if (!box) throw new Error(`no handle ${dir}`);
  return centre(box);
}

export function renderedBox(project: string, id: string, screen = "login"): [number, number, number, number] {
  const result = runCli(project, ["inspect", screen, "--json", "--node", id]);
  expect(result.status, result.stderr).toBe(0);
  return JSON.parse(result.stdout).data.root.box;
}

export async function rowCentre(page: Page, id: string): Promise<{ x: number; y: number }> {
  const box = await page.getByTestId(`layer-${id}`).boundingBox();
  if (!box) throw new Error(`no row ${id}`);
  return centre(box);
}

export function designSnapshot(project: string): Record<string, string> {
  const out: Record<string, string> = {};
  const root = path.join(project, "design");
  const walk = (dir: string) => {
    for (const entry of readdirSync(dir)) {
      const full = path.join(dir, entry);
      if (entry === ".protodactyl" || entry.endsWith(".protodactyl-tmp")) continue;
      try {
        if (statSync(full).isDirectory()) walk(full);
        else out[path.relative(root, full).replaceAll("\\", "/")] = readFileSync(full, "utf8");
      } catch {
        continue;
      }
    }
  };
  walk(root);
  return out;
}

export function sameSnapshot(a: Record<string, string>, b: Record<string, string>): boolean {
  const keys = new Set([...Object.keys(a), ...Object.keys(b)]);
  for (const key of keys) if (a[key] !== b[key]) return false;
  return true;
}
