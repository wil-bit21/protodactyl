import { expect, type Page } from "@playwright/test";
import { readdirSync, readFileSync } from "node:fs";
import path from "node:path";

export const tokensFile = (project: string) => path.join(project, "design", "tokens.json");
export const componentFile = (project: string, id: string) => path.join(project, "design", "components", `${id}.json`);
export const screenFile = (project: string, id: string) => path.join(project, "design", "screens", `${id}.json`);

export const readJson = (file: string): any => JSON.parse(readFileSync(file, "utf8"));
export const readBytes = (file: string) => readFileSync(file);

export function tokenValue(project: string, dotted: string): any {
  let node = readJson(tokensFile(project));
  for (const part of dotted.split(".")) node = node?.[part];
  return node?.$value;
}

export async function openTokensTab(page: Page, url: string): Promise<void> {
  await page.goto(`${url}#/screen/login`);
  await expect(page.getByTestId("canvas-image")).toBeVisible();
  await page.getByTestId("left-tab-tokens").click();
  await expect(page.getByTestId("tokens-table")).toBeVisible();
}

export async function editCell(page: Page, path: string, mode: string, text: string): Promise<void> {
  await page.getByTestId(`token-cell-${path}-${mode}`).click();
  const input = page.getByTestId(`token-input-${path}-${mode}`);
  await input.fill(text);
  await input.press("Enter");
}

export async function shot(page: Page, name: string): Promise<void> {
  const dir = process.env.PROTODACTYL_SHOT_DIR;
  if (!dir) return;
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.waitForTimeout(400);
  await page.screenshot({ path: path.join(dir, `task-5-${name}.png`) });
}

export function designSnapshot(project: string): Record<string, string> {
  const out: Record<string, string> = {};
  const walk = (dir: string) => {
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      if (entry.name === ".protodactyl") continue;
      const full = path.join(dir, entry.name);
      if (entry.isDirectory()) walk(full);
      else {
        try {
          out[path.relative(project, full).replace(/\\/g, "/")] = readFileSync(full).toString("base64");
        } catch {
          continue;
        }
      }
    }
  };
  walk(path.join(project, "design"));
  return out;
}

export function changedFiles(before: Record<string, string>, after: Record<string, string>): string[] {
  return [...new Set([...Object.keys(before), ...Object.keys(after)])].filter((name) => before[name] !== after[name]).sort();
}

export async function holdSocket(page: Page): Promise<{ block: () => void }> {
  const state = { blocked: false };
  await page.routeWebSocket(/\/ws/, (socket) => {
    const server = socket.connectToServer();
    socket.onMessage((message) => server.send(message));
    server.onMessage((message) => {
      if (!state.blocked) socket.send(message);
    });
  });
  return {
    block: () => {
      state.blocked = true;
    },
  };
}

export async function selectLabelInGrid(page: Page): Promise<void> {
  const cell = page.getByTestId("variant-cell-0");
  await expect(cell).toBeVisible();
  await page.waitForTimeout(600);
  const box = await cell.boundingBox();
  if (!box) throw new Error("no cell box");
  const zoom = Number(await page.getByTestId("component-canvas-stage").getAttribute("data-zoom"));
  await page.mouse.click(box.x + 30 * zoom, box.y + 22 * zoom);
  await expect(page.getByTestId("component-node-id")).toHaveText("label");
}
