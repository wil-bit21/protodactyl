import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import type { Page } from "@playwright/test";
import { runCli } from "./server";

export interface AuthoredScreen {
  device?: string;
  mode?: string;
  fill?: string;
}

export interface AuthoredProject {
  screens: Record<string, AuthoredScreen>;
  start?: string;
  links?: Record<string, unknown>[];
  targets?: string[];
}

function screenFile(id: string, screen: AuthoredScreen): Record<string, unknown> {
  return {
    schema: "protodactyl/1",
    id,
    device: screen.device ?? "pixel-8",
    ...(screen.mode ? { mode: screen.mode } : {}),
    root: {
      id: "root",
      type: "frame",
      layout: { mode: "column", padding: 24, gap: 16 },
      size: { w: "fill", h: "fill" },
      ...(screen.fill ? { fill: screen.fill } : {}),
      children: [
        { id: "title", type: "text", text: `The ${id} screen`, size: { w: "hug", h: "hug" } },
        { id: "gap", type: "frame", size: { w: "fill", h: "fill" } },
        { id: "go", type: "rect", size: { w: "fill", h: 48 }, fill: "#2563EB" },
      ],
    },
  };
}

export function authorProject(wanted: AuthoredProject): string {
  const project = mkdtempSync(path.join(tmpdir(), "protodactyl-e2e-"));
  const made = runCli(project, ["init"]);
  if (made.status !== 0) throw new Error(made.stderr);
  for (const [id, screen] of Object.entries(wanted.screens)) {
    writeFileSync(path.join(project, "design", "screens", `${id}.json`), `${JSON.stringify(screenFile(id, screen), null, 2)}\n`);
  }
  if (wanted.links || wanted.start) {
    const flows = { schema: "protodactyl/1", ...(wanted.start ? { start: wanted.start } : {}), links: wanted.links ?? [] };
    writeFileSync(path.join(project, "design", "flows.json"), `${JSON.stringify(flows, null, 2)}\n`);
  }
  const targets = runCli(project, ["config", "set", `targets=${JSON.stringify(wanted.targets ?? [])}`]);
  if (targets.status !== 0) throw new Error(targets.stderr);
  const valid = runCli(project, ["validate"]);
  if (valid.status !== 0) throw new Error(`${valid.stdout}${valid.stderr}`);
  return project;
}

export async function pixelOf(page: Page, png: Buffer, at: { x: number; y: number }): Promise<number[]> {
  return page.evaluate(
    async ({ base64, x, y }) => {
      const raw = Uint8Array.from(atob(base64), (letter) => letter.charCodeAt(0));
      const bitmap = await createImageBitmap(new Blob([raw], { type: "image/png" }));
      const canvas = document.createElement("canvas");
      canvas.width = bitmap.width;
      canvas.height = bitmap.height;
      const context = canvas.getContext("2d")!;
      context.drawImage(bitmap, 0, 0);
      return [...context.getImageData(Math.round(x * bitmap.width), Math.round(y * bitmap.height), 1, 1).data];
    },
    { base64: png.toString("base64"), x: at.x, y: at.y },
  );
}
