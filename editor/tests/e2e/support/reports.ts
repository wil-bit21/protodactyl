import { cpSync, mkdtempSync, readdirSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { binaryPath, repoRoot } from "./server";
import { spawnSync } from "node:child_process";

export interface Generated {
  project: string;
  dir: string;
  reportDir: string;
}

function copyOf(name: string): string {
  const root = mkdtempSync(path.join(tmpdir(), "protodactyl-e2e-"));
  cpSync(path.join(repoRoot, "fixtures", name), root, { recursive: true });
  return root;
}

function run(project: string, args: string[]): string {
  const result = spawnSync(binaryPath(), [...args, "--project", project], { encoding: "utf8" });
  if (result.status !== 0 && !result.stdout.includes("\"ok\":true")) throw new Error(`protodactyl ${args.join(" ")} failed: ${result.stderr || result.stdout}`);
  return result.stdout;
}

function newest(root: string): string {
  const names = readdirSync(root).filter((name) => !name.includes("-all") && !name.endsWith(".tmp"));
  names.sort();
  const last = names[names.length - 1];
  if (!last) throw new Error(`no report folder in ${root}`);
  return last;
}

export function generateCompare(capture = "shifted", screen = "login"): Generated {
  const project = copyOf("compare");
  run(project, ["compare", screen, "--capture", path.join(project, "captures", capture), "--json"]);
  const root = path.join(project, "design", ".protodactyl", "reports");
  const dir = newest(root);
  return { project, dir, reportDir: path.join(root, dir) };
}

export function generateImport(): Generated {
  const project = copyOf("import");
  run(project, ["import", "web", "welcome", "--capture", path.join(project, "captures", "welcome"), "--json"]);
  const root = path.join(project, "design", ".protodactyl", "imports");
  const dir = newest(root);
  return { project, dir, reportDir: path.join(root, dir) };
}
