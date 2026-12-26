import { spawn, spawnSync, type ChildProcess } from "node:child_process";
import { cpSync, existsSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
export const repoRoot = path.resolve(here, "../../../..");

export function binaryPath(): string {
  if (process.env.PROTODACTYL_BIN) return process.env.PROTODACTYL_BIN;
  const name = process.platform === "win32" ? "protodactyl.exe" : "protodactyl";
  return path.join(repoRoot, "target", "debug", name);
}

export interface RunningServer {
  url: string;
  project: string;
  child: ChildProcess;
  stop(): void;
}

export function copyFixture(name: string): string {
  const root = mkdtempSync(path.join(tmpdir(), "protodactyl-e2e-"));
  cpSync(path.join(repoRoot, "fixtures", name), root, { recursive: true });
  return root;
}

export function runCli(project: string, args: string[]): { status: number | null; stdout: string; stderr: string } {
  const result = spawnSync(binaryPath(), [...args, "--project", project], { encoding: "utf8" });
  return { status: result.status, stdout: result.stdout, stderr: result.stderr };
}

export async function startServer(project: string): Promise<RunningServer> {
  const bin = binaryPath();
  if (!existsSync(bin)) throw new Error(`protodactyl binary not found at ${bin}`);
  const port = process.env.PROTODACTYL_E2E_PORT ?? "0";
  const child = spawn(bin, ["serve", "--no-open", "--json", "--port", port, "--project", project], {
    stdio: ["ignore", "pipe", "pipe"],
  });
  const stop = () => {
    if (child.exitCode === null && !child.killed) child.kill();
  };
  child.stderr!.resume();
  try {
    const url = await new Promise<string>((resolve, reject) => {
      let buffer = "";
      const timer = setTimeout(() => reject(new Error("server did not announce a url")), 20000);
      const onError = (error: Error) => reject(error);
      const onExit = (code: number | null) => reject(new Error(`server exited with ${code}`));
      const detach = () => {
        clearTimeout(timer);
        child.off("error", onError);
        child.off("exit", onExit);
        child.stdout!.off("data", onData);
        child.stdout!.resume();
      };
      child.on("error", onError);
      child.on("exit", onExit);
      const onData = (chunk: Buffer) => {
        buffer += chunk.toString();
        const line = buffer.split("\n").find((entry) => entry.trim().startsWith("{"));
        if (!line) return;
        try {
          const parsed = JSON.parse(line);
          detach();
          resolve(parsed.data.url as string);
        } catch (error) {
          detach();
          reject(error);
        }
      };
      child.stdout!.on("data", onData);
    });
    return { url, project, child, stop };
  } catch (error) {
    stop();
    throw error;
  }
}

export function cleanup(server: RunningServer | null, project: string | null): void {
  server?.stop();
  if (project) rmSync(project, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
}
