import { expect, type Page } from "@playwright/test";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";

export type Json = Record<string, any>;

export function screenPath(project: string, id: string): string {
  return path.join(project, "design", "screens", `${id}.json`);
}

export function screenExists(project: string, id: string): boolean {
  return existsSync(screenPath(project, id));
}

export function readScreen(project: string, id: string): Json {
  return JSON.parse(readFileSync(screenPath(project, id), "utf8"));
}

export function screenBytes(project: string, id: string): Buffer {
  return readFileSync(screenPath(project, id));
}

export function flowsPath(project: string): string {
  return path.join(project, "design", "flows.json");
}

export function readFlows(project: string): Json {
  return JSON.parse(readFileSync(flowsPath(project), "utf8"));
}

export function flowsBytes(project: string): Buffer {
  return readFileSync(flowsPath(project));
}

export function overridesOf(project: string, screen: string, state: string): Json[] {
  return readScreen(project, screen).states?.[state]?.overrides ?? [];
}

export function baseNode(project: string, screen: string, id: string): Json {
  const find = (node: Json): Json | null => {
    if (node.id === id) return node;
    for (const child of node.children ?? []) {
      const found = find(child);
      if (found) return found;
    }
    return null;
  };
  const found = find(readScreen(project, screen).root);
  if (!found) throw new Error(`no node ${id}`);
  return found;
}

export async function openScreen(page: Page, url: string, screen: string, state: string | null = null): Promise<void> {
  await page.goto(`${url}#/screen/${screen}`);
  await expect(page.getByTestId("canvas-image")).toBeVisible();
  if (state) {
    await page.getByTestId(`state-${screen}@${state}`).click();
    await expect(page.getByTestId("state-picker")).toHaveValue(state);
  }
}

export async function selectLayer(page: Page, node: string): Promise<void> {
  await page.getByTestId(`layer-${node}`).click();
  await expect(page.getByTestId("inspector-id")).toHaveText(node);
  await expect(page.getByTestId("properties")).toBeVisible();
}

export async function enter(page: Page, testid: string, value: string): Promise<void> {
  const field = page.getByTestId(testid);
  await field.fill(value);
  await field.press("Enter");
}

export async function shot(page: Page, name: string): Promise<void> {
  const dir = process.env.PROTODACTYL_SHOT_DIR;
  if (!dir) return;
  await page.setViewportSize({ width: 1440, height: 1000 });
  await page.waitForTimeout(300);
  await page.screenshot({ path: path.join(dir, name) });
}

export function editScreen(project: string, id: string, change: (file: Json) => void): void {
  const file = readScreen(project, id);
  change(file);
  writeFileSync(screenPath(project, id), JSON.stringify(file, null, 2) + "\n");
}

export interface Socket {
  hold: () => void;
  release: () => void;
}

export async function holdableSocket(page: Page): Promise<Socket> {
  const state = { held: false, queue: [] as (string | Buffer)[], send: null as null | ((message: string | Buffer) => void) };
  await page.routeWebSocket(/\/ws/, (ws) => {
    const server = ws.connectToServer();
    state.send = (message) => ws.send(message);
    ws.onMessage((message) => server.send(message));
    server.onMessage((message) => {
      if (state.held) state.queue.push(message);
      else ws.send(message);
    });
  });
  return {
    hold: () => {
      state.held = true;
    },
    release: () => {
      state.held = false;
      for (const message of state.queue.splice(0)) state.send?.(message);
    },
  };
}
