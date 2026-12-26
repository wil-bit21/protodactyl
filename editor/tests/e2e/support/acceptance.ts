import { cpSync, mkdirSync, mkdtempSync, readdirSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { binaryPath, repoRoot } from "./server";

export interface ReviewProject {
  project: string;
  compareDir: string;
  importDir: string;
}

function run(project: string, args: string[]): void {
  const result = spawnSync(binaryPath(), [...args, "--project", project], { encoding: "utf8" });
  if (result.error) throw result.error;
  if (!result.stdout.includes("\"data\"")) throw new Error(`protodactyl ${args.join(" ")} failed: ${result.stderr || result.stdout}`);
}

function newest(root: string): string {
  const names = readdirSync(root).filter((name) => !name.includes("-all") && !name.endsWith(".tmp"));
  names.sort();
  const last = names[names.length - 1];
  if (!last) throw new Error(`no report folder in ${root}`);
  return last;
}

export function expoReviewProject(): ReviewProject {
  const project = mkdtempSync(path.join(tmpdir(), "protodactyl-review-"));
  cpSync(path.join(repoRoot, "examples", "expo", "design"), path.join(project, "design"), { recursive: true });
  mkdirSync(path.join(project, "captures"), { recursive: true });
  cpSync(path.join(repoRoot, "fixtures", "compare", "captures", "shifted"), path.join(project, "captures", "login"), { recursive: true });
  cpSync(path.join(repoRoot, "fixtures", "import", "captures", "welcome"), path.join(project, "captures", "welcome"), { recursive: true });
  run(project, ["compare", "login", "--capture", path.join(project, "captures", "login"), "--json"]);
  run(project, ["import", "web", "welcome", "--capture", path.join(project, "captures", "welcome"), "--json"]);
  return {
    project,
    compareDir: newest(path.join(project, "design", ".protodactyl", "reports")),
    importDir: newest(path.join(project, "design", ".protodactyl", "imports")),
  };
}
