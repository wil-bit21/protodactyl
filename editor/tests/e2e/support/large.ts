import { mkdirSync, writeFileSync } from "node:fs";
import path from "node:path";

export const REPORT_FOLDERS = 50;

export function addReports(project: string, screens: string[], count = REPORT_FOLDERS): void {
  const root = path.join(project, "design", ".protodactyl", "reports");
  for (let index = 0; index < count; index += 1) {
    const screen = screens[index % screens.length];
    const stamp = `20261201T09${String(Math.floor(index / 60)).padStart(2, "0")}${String(index % 60).padStart(2, "0")}Z`;
    const dir = path.join(root, `${stamp}-${screen}@default-web`);
    mkdirSync(dir, { recursive: true });
    const created = `2026-12-01T09:${String(Math.floor(index / 60)).padStart(2, "0")}:${String(index % 60).padStart(2, "0")}Z`;
    const report = {
      schema: "protodactyl/1",
      screen,
      state: null,
      target: "web",
      mode: "light",
      created,
      summary: { errors: index % 3, warnings: index % 5, infos: 1 },
    };
    writeFileSync(path.join(dir, "report.json"), JSON.stringify(report));
  }
}
